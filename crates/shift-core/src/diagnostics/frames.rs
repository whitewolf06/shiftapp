//! Align delayed ETW delivery to foreground CPU sample boundaries on the same QPC.
use shift_core::frame_bus::*;
use std::{collections::HashMap, process::Command, sync::atomic::Ordering::SeqCst};
use windows::Win32::System::Performance::QueryPerformanceFrequency;

#[derive(Default, Clone, serde::Serialize)]
pub(super) struct Metrics {
    pub frame_state: &'static str,
    pub fps: Option<f64>,
    pub frame_peak_ms: Option<f64>,
    pub frame_ago_ms: Option<u64>,
    pub frame_us: Option<String>,
}

#[derive(Default)]
struct Stream {
    target: Option<(u32, u64)>,
    last: Option<u32>,
    focus_since: u64,
    pending: Vec<(u64, u32, u32, u64)>,
    boundary: u64,
}

impl Stream {
    fn sample(&mut self, end: u64, hz: u64, target: Option<(u32, u64)>) -> Metrics {
        let start = std::mem::replace(&mut self.boundary, end);
        let same = self.target == target && target.is_some();
        self.target = target;
        let mut result = Metrics {
            frame_state: "waiting",
            ..Default::default()
        };
        if !same {
            self.focus_since = end;
            self.last = None
        }
        let mut streams = HashMap::<u32, Vec<(u64, u64)>>::new();
        self.pending.retain(|&(time, pid, chain, us)| {
            if time > end {
                return true;
            }
            if time > start
                && target.is_some_and(|t| t.0 == pid)
                && us > 0
                && us <= 86_400_000_000
                && time.saturating_sub(us.saturating_mul(hz) / 1_000_000) >= self.focus_since
            {
                streams.entry(chain).or_default().push((time, us));
            }
            false
        });
        let Some((chain, mut times)) = streams
            .into_iter()
            .max_by_key(|(id, t)| (t.len(), Some(*id) == self.last, *id))
        else {
            return result;
        };
        // Each row already measures a complete on-screen interval. Gaps
        // between reports (including missing data) are never treated as stalls.
        self.last = Some(chain);
        times.sort_unstable();
        times.dedup_by_key(|v| v.0);
        let mut intervals = Vec::with_capacity(times.len());
        let mut peak = (0, 0);
        for (time, us) in times {
            intervals.push(us);
            if us > peak.0 {
                peak = (us, time)
            }
        }
        if intervals.len() > 2048 {
            result.frame_state = "lost";
            return result;
        }
        let total = intervals.iter().sum::<u64>();
        result.frame_state = "displayed";
        result.fps = Some((intervals.len() as f64 * 10_000_000.0 / total as f64).round() / 10.);
        result.frame_peak_ms = Some(peak.0 as f64 / 1000.);
        result.frame_ago_ms = Some((end - peak.1).saturating_mul(1000) / hz);
        result.frame_us = Some(
            intervals
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join("|"),
        );
        result
    }
}

#[derive(Default)]
pub(super) struct Frames {
    view: Option<Mapping>,
    key: u64,
    hz: u64,
    cursor: u64,
    loss: u64,
    stream: Stream,
}
impl Frames {
    pub fn start() -> Self {
        let mut hz = 0;
        // SAFETY: frequency is written to a live stack slot.
        if unsafe { QueryPerformanceFrequency(&mut hz) }.is_err() || hz <= 0 {
            return Self::default();
        }
        let key = ticks() ^ ((std::process::id() as u64) << 32);
        let Ok(view) = Mapping::new(key, true) else {
            return Self::default();
        };
        view.bus().owner.store(1, SeqCst);
        let Some(mut path) = std::env::current_exe().ok() else {
            return Self::default();
        };
        path.set_file_name("shift-fps.exe");
        if !path.with_file_name("PresentMon-2.6.1-x64.exe").is_file() {
            return Self::default();
        }
        if Command::new(path).arg(key.to_string()).spawn().is_err() {
            return Self::default();
        }
        Self {
            view: Some(view),
            key,
            hz: hz as u64,
            cursor: 0,
            loss: 0,
            stream: Stream::default(),
        }
    }
    pub fn permission(&self) -> Option<String> {
        self.view
            .as_ref()
            .filter(|m| m.bus().status.load(SeqCst) == DENIED)
            .map(|_| self.key.to_string())
    }
    pub fn running(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|m| m.bus().status.load(SeqCst) == LIVE)
    }
    pub fn sample(&mut self, end: u64, target: Option<(u32, u64)>) -> Metrics {
        let empty = |frame_state| Metrics {
            frame_state,
            ..Default::default()
        };
        let Some(bus) = self.view.as_ref().map(Mapping::bus) else {
            return empty("missing");
        };
        bus.owner.store(ticks(), SeqCst);
        match bus.status.load(SeqCst) {
            DENIED => return empty("denied"),
            STARTING | 4 => return empty("starting"),
            LIVE if ticks().saturating_sub(bus.heartbeat.load(SeqCst)) < self.hz * 3 => {}
            _ => return empty("failed"),
        }
        let loss = bus.loss.load(SeqCst);
        let mut late = false;
        let ok = bus.drain(&mut self.cursor, |time, pid, chain, us| {
            if time <= self.stream.boundary && target.is_some_and(|x| x.0 == pid) {
                late = true
            }
            self.stream.pending.push((time, pid, chain, us))
        });
        if loss != std::mem::replace(&mut self.loss, loss)
            || !ok
            || late
            || self.stream.pending.len() > 2 * N as usize
        {
            self.stream = Stream::default();
            return empty("lost");
        }
        self.stream.sample(end, self.hz, target)
    }
}
impl Drop for Frames {
    fn drop(&mut self) {
        if let Some(view) = &self.view {
            view.bus().owner.store(0, SeqCst)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn displayed_intervals_are_aligned_without_bridging_streams_or_gaps() {
        let target = Some((7, 42));
        let mut s = Stream {
            pending: vec![
                (100, 7, 1, 20000),
                (150, 8, 1, 50000),
                (110, 7, 1, 10000),
                (120, 7, 1, 10000),
                (121, 7, 2, 60000),
                (220, 7, 1, 100000),
                (220, 7, 1, 100000),
                (230, 7, 1, 10000),
            ],
            ..Default::default()
        };
        assert!(s.sample(100, 1000, target).fps.is_none());
        let m = s.sample(225, 1000, target);
        assert_eq!(m.frame_state, "displayed");
        assert_eq!(m.frame_us.as_deref(), Some("10000|10000|100000"));
        assert_eq!(
            (m.fps, m.frame_peak_ms, m.frame_ago_ms),
            (Some(25.), Some(100.), Some(5))
        );
        assert_eq!(s.sample(240, 1000, target).fps, Some(100.));
        s.pending.push((2265, 7, 2, 16000));
        assert_eq!(s.sample(2280, 1000, target).frame_peak_ms, Some(16.));
        s.pending.push((2290, 7, 2, 30000));
        assert!(s.sample(2300, 1000, Some((7, 43))).fps.is_none());
        s.pending.push((2800, 7, 2, 549000));
        assert!(s.sample(2810, 1000, Some((7, 43))).fps.is_none());
        s.pending.push((3349, 7, 2, 549000));
        assert_eq!(
            s.sample(3380, 1000, Some((7, 43))).frame_peak_ms,
            Some(549.)
        );
    }
}
