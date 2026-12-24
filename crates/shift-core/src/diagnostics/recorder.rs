use super::{
    Context, Message, Shared,
    gpu::{Gpu, GpuReading},
    sensors::{Reading, Sensors},
    storage::{self, Log},
    temperature,
};
use std::{
    io,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};
use windows::Win32::System::SystemInformation::GetSystemTime;

#[derive(Clone, Default, serde::Serialize)]
pub(super) struct Sample {
    #[serde(flatten)]
    frames: super::frames::Metrics,
    #[serde(skip)]
    utc: windows::Win32::Foundation::SYSTEMTIME,
    #[serde(flatten)]
    system: Reading,
    #[serde(flatten)]
    drive: super::drive::Drive,
    #[serde(flatten)]
    gpu: GpuReading,
    cpu_temp_c: Option<f32>,
    docker: Option<String>,
    outside_docker: Option<String>,
    docker_elapsed_ms: Option<u64>,
    mark: u8,
}

impl Sample {
    fn csv(&self, elapsed: u128, game: bool) -> io::Result<(String, String)> {
        let t = self.utc;
        let mut row = format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z,{elapsed},{}",
            t.wYear,
            t.wMonth,
            t.wDay,
            t.wHour,
            t.wMinute,
            t.wSecond,
            t.wMilliseconds,
            u8::from(game)
        );
        let mut header = String::from("shiftapp_utc,elapsed_ms,game");
        let values = serde_json::to_value(self)?;
        for (name, v) in values.as_object().unwrap() {
            header.push(',');
            header.push_str(name);
            row.push(',');
            match v {
                serde_json::Value::Null => {}
                serde_json::Value::Number(n) => row.push_str(&n.to_string()),
                serde_json::Value::String(s)
                    if !s.contains([',', '"', '\n', '\r'])
                        && s.starts_with(|c: char| c.is_ascii_alphanumeric()) =>
                {
                    row.push_str(s)
                }
                _ => {}
            }
        }
        header.push('\n');
        row.push('\n');
        Ok((header, row))
    }
}

struct Capture {
    frames: super::frames::Frames,
    pending: Option<(Instant, u64, bool, Sample)>,
    id: u64,
    context: Context,
    start: Instant,
    next: Instant,
    gpu: Gpu,
    docker: crate::docker::stats::recording::Feed,
    last_docker: Option<(Instant, String)>,
    sensors: Sensors,
    recent: super::history::Recent,
    log: Log,
}

impl Capture {
    fn begin(dir: &Path, id: u64, context: Context) -> io::Result<Self> {
        let start = Instant::now();
        let log = Log::new(dir)?;
        let docker = crate::docker::stats::recording::Feed::start(context.docker());
        Ok(Self {
            frames: super::frames::Frames::start(),
            pending: None,
            id,
            context,
            start,
            next: start,
            gpu: Gpu::new(),
            docker,
            last_docker: None,
            sensors: Sensors::new(),
            recent: super::history::Recent::default(),
            log,
        })
    }

    fn write(&mut self, shared: &Shared, mark: bool) -> io::Result<()> {
        let (docker_elapsed_ms, docker, outside_docker) = self.docker.take(self.start);
        let disk = self.context.meters.disk();
        let now = Instant::now();
        let boundary = shift_core::frame_bus::ticks();
        let sample = Sample {
            // SAFETY: returns the UTC time by value. Preserve it across ETW delivery.
            utc: unsafe { GetSystemTime() },
            frames: Default::default(),
            drive: super::drive::Drive::sample(disk, now),
            docker,
            outside_docker,
            docker_elapsed_ms,
            mark: u8::from(mark),
            system: self.sensors.sample(&self.context),
            gpu: self.gpu.sample(),
            cpu_temp_c: temperature::cpu_temp_c(),
        };
        self.commit(shared)?;
        self.next = now + Duration::from_secs(1);
        self.pending = Some((now, boundary, self.context.game, sample));
        if !self.frames.running() {
            self.commit(shared)?
        }
        Ok(())
    }

    fn commit(&mut self, shared: &Shared) -> io::Result<()> {
        let Some((now, boundary, game, mut sample)) = self.pending.take() else {
            return Ok(());
        };
        sample.frames = self.frames.sample(
            boundary,
            sample
                .system
                .foreground_pid
                .zip(sample.system.foreground_creation),
        );
        let mark = sample.mark != 0;
        let (header, row) = sample.csv(now.duration_since(self.start).as_millis(), game)?;
        let usage = self.log.append(&header, &row)?;
        self.recent.append(&header, row);
        // The live status is also polled outside Diagnostics. Keep the large
        // container list in the recording, not in every panel status.
        sample.docker = None;
        sample.frames.frame_us = None;
        // Hold the slower Docker measurement only for live display, never in the CSV.
        if game != self.context.game {
            self.last_docker = None;
        } else if let Some(value) = &sample.outside_docker {
            self.last_docker = Some((now, value.clone()));
        } else if let Some((at, value)) = &self.last_docker
            && at.elapsed() <= Duration::from_secs(4)
        {
            sample.outside_docker = Some(value.clone());
        }
        if mark {
            self.log.flush()?;
        }
        let mut s = shared.lock().unwrap();
        s.usage = usage;
        if s.generation == self.id {
            s.samples += 1;
            s.marks += u64::from(mark);
            if s.recording && game == self.context.game {
                s.fps_permission = self.frames.permission();
                s.latest = Some(sample);
            }
        }
        Ok(())
    }

    fn finish(&mut self, shared: &Shared) -> io::Result<()> {
        if self.pending.is_some() && self.frames.running() {
            std::thread::sleep(Duration::from_millis(420));
        }
        self.commit(shared)?;
        self.log.flush()
    }
}

fn failed(dir: &Path, shared: &Shared, id: u64, error: io::Error) {
    let usage = storage::usage(dir);
    let mut s = shared.lock().unwrap();
    if let Ok(usage) = usage {
        s.usage = usage;
    }
    if s.generation == id {
        s.recording = false;
        s.automatic = false;
        s.latest = None;
        s.error = Some(format!("Не удалось записать диагностику. {error}"));
    }
}

pub(super) fn listen(dir: PathBuf, rx: Receiver<Message>, shared: Shared) {
    match storage::usage(&dir) {
        Ok(usage) => shared.lock().unwrap().usage = usage,
        Err(e) => failed(&dir, &shared, 0, e),
    }
    let mut active: Option<Capture> = None;
    loop {
        let request = match active.as_mut() {
            None => rx.recv().ok(),
            Some(capture) => {
                let left = capture.next.saturating_duration_since(Instant::now());
                match rx.recv_timeout(left) {
                    Ok(msg) => Some(msg),
                    Err(RecvTimeoutError::Disconnected) => None,
                    Err(RecvTimeoutError::Timeout) => {
                        if let Err(e) = capture.write(&shared, false) {
                            let id = capture.id;
                            active = None;
                            failed(&dir, &shared, id, e);
                        }
                        continue;
                    }
                }
            }
        };
        match request {
            Some(Message::Start(id, ctx)) => match Capture::begin(&dir, id, ctx) {
                Ok(capture) => active = Some(capture),
                Err(e) => failed(&dir, &shared, id, e),
            },
            Some(Message::Mark) => {
                if let Some(c) = &mut active
                    && let Err(e) = c.write(&shared, true)
                {
                    let id = c.id;
                    active = None;
                    failed(&dir, &shared, id, e);
                }
            }
            Some(Message::Recent(last, after, respond)) => {
                respond(
                    active
                        .as_ref()
                        .map(|c| c.recent.read(c.id, last, after))
                        .ok_or_else(|| "Запись уже остановлена.".to_string()),
                );
            }
            Some(Message::Flush(done)) => {
                if let Some(c) = &mut active
                    && let Err(e) = c.log.flush()
                {
                    let id = c.id;
                    active = None;
                    failed(&dir, &shared, id, e);
                }
                let _ = done.send(());
            }
            Some(Message::Context(ctx)) => {
                if let Some(c) = &mut active {
                    c.docker.update(ctx.docker());
                    if c.context.game != ctx.game {
                        c.sensors = Sensors::new();
                        c.last_docker = None;
                        shared.lock().unwrap().latest = None;
                    }
                    c.context = ctx;
                }
            }
            Some(Message::Stop(id)) => {
                if let Some(mut c) = active.take()
                    && let Err(e) = c.finish(&shared)
                {
                    failed(&dir, &shared, id, e)
                }
            }
            None => {
                if let Some(mut c) = active {
                    let _ = c.finish(&shared);
                }
                break;
            }
        }
    }
}

#[cfg(test)]
#[test]
fn csv_matches_the_header_even_without_sensors() {
    let mut sample = Sample::default();
    sample.system.foreground_exe = Some("=BAD,cell".into());
    sample.docker = Some("aaaaaaaaaaaa~web-api~web~3.15~90~0".into());
    sample.docker_elapsed_ms = Some(115);
    sample.system.outside = Some("7~cargo.exe~demo~2.12~90~worktree~1".into());
    sample.outside_docker = Some("aaaaaaaaaaaa~web-api~web~3.15~90~late~0".into());
    let (header, row) = sample.csv(137, true).unwrap();
    assert!(header.contains("docker_elapsed_ms"));
    assert!(header.contains("outside_docker"));
    assert!(row.contains("~worktree~1"));
    assert!(row.contains("~late~0"));
    assert!(row.contains("aaaaaaaaaaaa~web-api~web~3.15~90~0"));
    assert!(header.contains("gpu_temp_c"));
    assert!(row.contains("Z,137,1,"));
    assert_eq!(header.split(',').count(), row.split(',').count());
    assert!(!row.contains("BAD"));
}
