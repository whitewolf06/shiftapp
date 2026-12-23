//! Reuse the guard's two-second sample, even when the panel and MCP are off.
use crate::guard::Disk;
use std::time::{Duration, Instant};

#[derive(Clone, Default, serde::Serialize)]
pub(super) struct Drive {
    disk_c_busy_pct: Option<u32>,
    disk_c_queue: Option<f64>,
    disk_c_read_ms: Option<f64>,
    disk_c_write_ms: Option<f64>,
    disk_c_age_ms: Option<u64>,
}

impl Drive {
    pub fn sample(last: Option<(Instant, Disk)>, now: Instant) -> Self {
        let Some((at, disk)) = last else {
            return Self::default();
        };
        let Some(age) = now
            .checked_duration_since(at)
            .filter(|age| *age <= Duration::from_secs(3))
        else {
            return Self::default();
        };
        Self {
            disk_c_busy_pct: Some(disk.busy),
            disk_c_queue: Some(disk.queue),
            disk_c_read_ms: disk.read_ms,
            disk_c_write_ms: disk.write_ms,
            disk_c_age_ms: Some(age.as_millis() as u64),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_is_zero_but_future_stale_or_missing_samples_are_empty() {
        let at = Instant::now();
        let disk = Disk {
            busy: 0,
            queue: 0.0,
            read_ms: None,
            write_ms: Some(0.0),
        };
        let sample = Some((at, disk));
        let idle = Drive::sample(sample, at + Duration::from_secs(3));
        assert_eq!(idle.disk_c_busy_pct, Some(0));
        assert_eq!(idle.disk_c_queue, Some(0.0));
        assert_eq!(idle.disk_c_read_ms, None);
        assert_eq!(idle.disk_c_write_ms, Some(0.0));
        assert_eq!(idle.disk_c_age_ms, Some(3000));
        for absent in [
            Drive::sample(None, at),
            Drive::sample(sample, at + Duration::from_millis(3001)),
            Drive::sample(Some((at + Duration::from_secs(1), disk)), at),
        ] {
            let json = serde_json::to_value(absent).unwrap();
            assert!(json.as_object().unwrap().values().all(|v| v.is_null()));
        }
    }
}
