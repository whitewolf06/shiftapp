mod disk;
mod history;
mod pressure;
#[cfg(test)]
mod tests;

use crate::{agent_hub::Dashboard, popup::Meters, window};
pub use history::Events;
use history::{Incident, KEEP, Outcome};
pub(crate) use pressure::Disk;
pub use pressure::Sample;
use pressure::{Change, Detector};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::mpsc::{self, Sender},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
pub struct Guard {
    detector: Detector,
    sample: Sample,
    measured: Option<Instant>,
    pub rows: Events,
    pub error: bool,
    pub notice: Option<String>,
}

impl Guard {
    pub fn disk(&self) -> Option<(Instant, Disk)> {
        Some((self.measured?, self.sample.disk?))
    }

    pub fn snapshot(&self, count: usize) -> Value {
        json!({
            "active":self.detector.active,
            "sample":self.sample,
            "log_error":self.error,
            "incidents":self.rows.iter().take(count).collect::<Vec<_>>()
        })
    }

    pub fn update(
        &mut self,
        sample: Sample,
        budget: &mut shift_core::agents::Budget,
        at_ms: u64,
    ) -> bool {
        self.sample = sample;
        self.measured = Some(Instant::now());
        let change = self.detector.observe(sample);
        let (limited, failed) = budget.protect(self.detector.active.is_some());
        match change {
            Some(Change::Start(cause)) => {
                self.rows.push_front(Incident {
                    at_ms,
                    game: budget.game,
                    cause,
                    sample,
                    limited,
                    failed,
                    end_ms: None,
                    outcome: Outcome::Active,
                });
                self.rows.truncate(KEEP);
                self.notice = Some(format!(
                    "{} · Тяжёлые заявки через MCP отложены. Групп с лимитом CPU — {limited}. Подробности в разделе «ИИ-агенты».",
                    cause.label()
                ));
            }
            Some(change) => {
                self.notice = None;
                if let Some(last) = self.rows.front_mut() {
                    last.end_ms = Some(at_ms);
                    last.failed = last.failed.max(failed);
                    last.outcome = if change == Change::End {
                        Outcome::Recovered
                    } else {
                        Outcome::SensorLost
                    };
                }
            }
            None => {
                // A runner can join just after admission, or a failed cap can
                // succeed on retry. Keep the peak until the closing write.
                if self.detector.active.is_some()
                    && let Some(last) = self.rows.front_mut()
                {
                    last.limited = last.limited.max(limited);
                    last.failed = last.failed.max(failed);
                }
                return false;
            }
        }
        true
    }
}

pub struct Monitor(Sender<()>);
impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

pub fn start(view: Dashboard, dir: &Path, address: isize) -> Result<Monitor, String> {
    let dir = dir.to_owned();
    let (tx, stop) = mpsc::channel();
    let (save, rx) = mpsc::sync_channel(1);
    let writer = view.clone();
    let folder = dir.clone();
    thread::Builder::new()
        .name("incident-log".into())
        .spawn(move || history::writer(&folder, rx, writer))
        .map_err(|e| e.to_string())?;
    thread::Builder::new()
        .name("overload".into())
        .spawn(move || {
            match history::read(&dir) {
                Ok(events) => view.guard_restore(events),
                Err(_) => view.guard_io(true),
            }
            let mut meters = Meters::default();
            meters.sample();
            let mut disk = disk::Query::open();
            let mut misses = 0;
            while matches!(
                stop.recv_timeout(Duration::from_secs(2)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                let drive = disk.as_ref().and_then(disk::Query::read);
                misses = if drive.is_none() { misses + 1 } else { 0 };
                if misses >= 30 {
                    disk = disk::Query::open();
                    misses = 0;
                }
                let sample = Sample {
                    cpu: meters.sample().0,
                    free_mib: meters.available_mib(),
                    disk: drive,
                };
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;
                if view.guard_update(sample, now) {
                    let _ = save.try_send(());
                    window::notify(address, window::PRESSURE);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Monitor(tx))
}
