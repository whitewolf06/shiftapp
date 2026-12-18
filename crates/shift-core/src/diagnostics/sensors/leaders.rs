//! Three biggest CPU deltas per interval, regardless of total utilization.
use super::{percent, safe_name};

struct Entry {
    pid: u32,
    name: String,
    ticks: u64,
}

#[derive(Default)]
pub(super) struct Leaders([Option<Entry>; 3]);

impl Leaders {
    pub(super) fn observe(&mut self, pid: u32, name: &[u16], ticks: u64) {
        if ticks == 0 || self.0[2].as_ref().is_some_and(|third| third.ticks >= ticks) {
            return;
        }
        let Some(name) = safe_name(name) else {
            return;
        };
        let mut candidate = Entry { pid, name, ticks };
        for slot in &mut self.0 {
            match slot {
                Some(old) if old.ticks < candidate.ticks => std::mem::swap(old, &mut candidate),
                Some(_) => (),
                None => {
                    *slot = Some(candidate);
                    break;
                }
            }
        }
    }

    pub(super) fn report(self, capacity: Option<u64>) -> Option<String> {
        let mut result = Vec::new();
        for entry in self.0.into_iter().flatten() {
            let pct = percent(entry.ticks, capacity)?;
            result.push(format!("{} {} {pct:.2}%", entry.pid, entry.name));
        }
        (!result.is_empty()).then(|| result.join(" | "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::sensors::{Process, Reading};
    use std::collections::HashMap;

    #[test]
    fn reports_only_three_positive_deltas_with_safe_names_in_descending_order() {
        let mut leaders = Leaders::default();
        for (pid, name, ticks) in [
            (2, "node.exe", 600),
            (3, "game.exe", 2400),
            (4, "worker.exe", 100),
            (5, "chrome.exe", 822),
            (6, "bad|name", 7000),
            (7, "vmmemWSL", 900),
            (8, "idle.exe", 0),
        ] {
            leaders.observe(pid, &name.encode_utf16().collect::<Vec<_>>(), ticks);
        }
        assert_eq!(
            leaders.report(Some(10_000)).as_deref(),
            Some("3 game.exe 24.00% | 7 vmmemWSL 9.00% | 5 chrome.exe 8.22%")
        );
    }

    #[test]
    fn quiet_baseline_counts_for_next_peak_and_omits_other_sessions() {
        let name = "app.exe".encode_utf16().collect::<Vec<_>>();
        let mut rows = [std::process::id(), 3, 5].map(|pid| Process {
            parent: 0,
            private: 0,
            key: (pid, 1),
            session: if pid == 3 { 0 } else { pid },
            name: &name,
            ticks: 100,
            ws: 0,
        });
        let mut before = HashMap::new();
        for (cpu, expected) in [
            (80.0, None),
            (42.0, Some("3 app.exe 9.00%")),
            (85.0, Some("3 app.exe 9.00%")),
        ] {
            rows[1].ticks += 9;
            rows[2].ticks += 80;
            let mut reading = Reading {
                cpu_pct: Some(cpu),
                ..Default::default()
            };
            reading.processes(&rows, &[], None, &mut before, Some(100));
            assert_eq!(reading.top_cpu.as_deref(), expected);
        }
    }
}
