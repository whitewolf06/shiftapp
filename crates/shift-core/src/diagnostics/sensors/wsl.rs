//! On-demand WSL counters for the Docker panel. No timers or VM handles.
use super::{Identity, Process, Snapshot, matches_name};
use std::time::{Duration, Instant};

pub(super) fn is_vm(name: &[u16]) -> bool {
    matches_name(name, b"vmmemWSL") || matches_name(name, b"vmmemWSL.exe")
}

#[derive(Default)]
pub(crate) struct WslMeter {
    buffer: Snapshot,
    previous: Option<Frame>,
}

impl WslMeter {
    pub(crate) fn sample(&mut self) -> (Option<f64>, Option<u64>) {
        let Some(processes) = self.buffer.read() else {
            self.previous = None;
            return (None, None);
        };
        measure(&mut self.previous, Instant::now(), &processes)
    }
}

struct Frame {
    at: Instant,
    ticks: Vec<(Identity, u64)>,
}

impl Frame {
    fn cpu_since(&self, old: &Self) -> Option<f64> {
        let elapsed = self.at.checked_duration_since(old.at)?;
        // Ignore rapid refreshes and gaps longer than three normal polls.
        if !(Duration::from_millis(250)..=Duration::from_secs(6)).contains(&elapsed)
            || self.ticks.len() != old.ticks.len()
        {
            return None;
        }
        let mut used = 0u64;
        for &(key, ticks) in &self.ticks {
            let &(_, before) = old.ticks.iter().find(|(id, _)| key.1 != 0 && *id == key)?;
            used = used.checked_add(ticks.checked_sub(before)?)?;
        }
        // NT ticks are 100 ns. As in Docker stats, 100% means one logical CPU.
        Some(100.0 * used as f64 / 10_000_000.0 / elapsed.as_secs_f64())
    }
}

fn measure(
    previous: &mut Option<Frame>,
    at: Instant,
    processes: &[Process<'_>],
) -> (Option<f64>, Option<u64>) {
    let mut ticks = Vec::new();
    let mut bytes = Some(0_u64);
    for p in processes.iter().filter(|p| is_vm(p.name)) {
        ticks.push((p.key, p.ticks));
        bytes = bytes.and_then(|n| n.checked_add(p.ws));
    }
    if ticks.is_empty() {
        *previous = None;
        return (None, None);
    }
    let current = Frame { at, ticks };
    let cpu = previous.as_ref().and_then(|old| current.cpu_since(old));
    *previous = Some(current);
    (cpu, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_core_units_exact_bytes_and_no_stale_deltas() {
        let vm = "vmmemWSL.exe".encode_utf16().collect::<Vec<_>>();
        let other = "vmmem".encode_utf16().collect::<Vec<_>>();
        let mut previous = None;
        let start = Instant::now();
        let mut read = |sec, creation, ticks, name| {
            let process = Process {
                parent: 0,
                private: 0,
                key: (42, creation),
                ticks,
                name,
                session: 0,
                ws: 1_234_567,
            };
            measure(&mut previous, start + Duration::from_secs(sec), &[process])
        };
        assert_eq!(read(0, 7, 0, &vm), (None, Some(1_234_567)));
        assert_eq!(read(2, 7, 30_000_000, &vm).0, Some(150.0));
        assert_eq!(read(4, 7, 30_000_000, &vm).0, Some(0.0));
        assert_eq!(read(6, 8, 40_000_000, &vm).0, None);
        assert_eq!(read(8, 8, 10, &vm).0, None);
        assert_eq!(read(20, 8, 20, &vm).0, None);
        assert_eq!(read(22, 8, 30, &other), (None, None));
        assert_eq!(read(24, 8, 40, &vm).0, None);
    }
}
