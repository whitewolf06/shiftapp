//! Only process basenames and a verified project label can reach the recording.
use super::{Identity, MIB, Process, Reading, percent, safe_name};
use std::{
    collections::{HashMap, VecDeque},
    time::Instant,
};

#[derive(Default)]
pub(super) struct Detail {
    labels: HashMap<Identity, Option<crate::targets::DiagnosticProject>>,
    memory: HashMap<Identity, VecDeque<(u64, u64)>>,
    start: Option<Instant>,
}

fn rising(samples: &mut VecDeque<(u64, u64)>, now: u64, mib: u64) -> Option<u64> {
    if samples.back().is_none_or(|(at, _)| now >= at + 30) {
        samples.push_back((now, mib));
    }
    while samples.len() > 11 {
        samples.pop_front();
    }
    let &(at, first) = samples.front()?;
    let increases = samples
        .iter()
        .zip(samples.iter().skip(1))
        .filter(|(a, b)| b.1 > a.1)
        .count();
    (now >= at + 300 && increases >= 7 && mib >= 1024 && mib >= first + 512).then_some(first)
}

type Index<'a> = HashMap<u32, &'a Process<'a>>;
fn chain<'a>(mut p: &'a Process<'a>, index: &Index<'a>) -> Vec<&'a Process<'a>> {
    let mut path = vec![p];
    while path.len() < 10 {
        let Some(&parent) = index.get(&p.parent) else {
            break;
        };
        if parent.key.1 > p.key.1
            || parent.session != p.session
            || path.iter().any(|n| n.key == parent.key)
            || [
                b"explorer.exe".as_slice(),
                b"services.exe",
                b"wininit.exe",
                b"svchost.exe",
            ]
            .iter()
            .any(|name| super::matches_name(parent.name, name))
        {
            break;
        }
        path.push(parent);
        p = parent;
    }
    path.reverse();
    path
}

#[derive(Default)]
struct Branch {
    ticks: u64,
    private: u64,
    count: usize,
    peak: u64,
    pid: u32,
}

impl Detail {
    pub fn fill(
        &mut self,
        reading: &mut Reading,
        rows: &[Process<'_>],
        previous: &HashMap<Identity, u64>,
        total: Option<u64>,
    ) {
        let now = self
            .start
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs();
        let session = rows
            .iter()
            .find(|p| p.key.0 == std::process::id())
            .map(|p| p.session);
        let index: Index = rows
            .iter()
            .filter(|p| p.session == 0 || Some(p.session) == session)
            .map(|p| (p.key.0, p))
            .collect();
        let alive = |key: &Identity| index.get(&key.0).is_some_and(|p| p.key == *key);
        self.labels.retain(|key, _| alive(key));
        self.memory.retain(|key, _| alive(key));
        let mut branches = HashMap::<u32, Branch>::new();
        let mut warnings = Vec::new();
        for &p in index.values() {
            if Some(p.session) == session && p.private > 0 {
                let mib = p.private / MIB;
                let first = rising(self.memory.entry(p.key).or_default(), now, mib);
                if (first.is_some() || mib >= 4096)
                    && let Some(name) = safe_name(p.name)
                {
                    let label = self.project(p, &name);
                    let reason = first
                        .map(|start| format!("рост с {start} МиБ"))
                        .unwrap_or_else(|| "большой объём".into());
                    warnings.push((
                        mib,
                        format!("{} {name}{label} · {mib} МиБ · {reason}", p.key.0),
                    ));
                }
            }
            let path = chain(p, &index);
            let branch = branches.entry(path[0].key.0).or_default();
            branch.private = branch.private.saturating_add(p.private);
            branch.count += 1;
            let used = previous
                .get(&p.key)
                .and_then(|old| p.ticks.checked_sub(*old))
                .unwrap_or(0);
            if used > branch.peak {
                branch.peak = used;
                branch.pid = p.key.0;
            }
            branch.ticks = branch.ticks.saturating_add(used);
        }
        warnings.sort_unstable_by(|a, b| b.cmp(a));
        if !warnings.is_empty() {
            reading.growth = Some(
                warnings
                    .into_iter()
                    .take(3)
                    .map(|(_, s)| s)
                    .collect::<Vec<_>>()
                    .join("|"),
            );
        }
        let mut active: Vec<_> = branches.values().filter(|b| b.ticks > 0).collect();
        active.sort_unstable_by_key(|b| std::cmp::Reverse((b.ticks, b.pid)));
        let mut lines = Vec::new();
        for b in active.into_iter().take(3) {
            let Some(cpu) = percent(b.ticks, total) else {
                break;
            };
            let hot = index[&b.pid];
            let mut route = Vec::new();
            let path = chain(hot, &index);
            let root = path[0].key;
            for p in path {
                let name = safe_name(p.name).unwrap_or_else(|| "PID".into());
                let label = if Some(p.session) == session {
                    self.project(p, &name)
                } else {
                    String::new()
                };
                route.push(format!("{name} #{}{label}", p.key.0));
            }
            let started = (hot.key.1 / 10_000).saturating_sub(11_644_473_600_000);
            // The number is the hot process start time. The counters cover the whole branch.
            lines.push(format!(
                "{started}~{}~{cpu:.2}~{}~{}~{}-{}",
                route.join(" → "),
                b.private / MIB,
                b.count,
                root.0,
                root.1
            ));
        }
        if !lines.is_empty() {
            reading.branches = Some(lines.join("|"));
        }
    }

    fn project(&mut self, p: &Process<'_>, name: &str) -> String {
        self.info(p, name)
            .map(|s| format!(" [{}]", s.label()))
            .unwrap_or_default()
    }

    pub(super) fn info(
        &mut self,
        p: &Process<'_>,
        name: &str,
    ) -> Option<&crate::targets::DiagnosticProject> {
        self.labels
            .entry(p.key)
            .or_insert_with(|| crate::targets::diagnostic_project(p.key.0, p.key.1, name))
            .as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sustained_growth_ignores_a_single_spike() {
        let mut history = VecDeque::new();
        for i in 0..10 {
            assert_eq!(rising(&mut history, i * 30, 500 + 60 * i), None);
        }
        assert_eq!(rising(&mut history, 300, 1100), Some(500));
        let mut history = VecDeque::from([(0, 200)]);
        assert_eq!(rising(&mut history, 300, 8000), None);
    }

    #[test]
    fn branch_reports_sum_once_and_rejects_reused_parent() {
        let name = "app.exe".encode_utf16().collect::<Vec<_>>();
        let mut rows = [1, 2, 3].map(|pid| Process {
            key: (pid, pid as u64),
            session: 0,
            parent: pid - 1,
            ticks: pid as u64,
            private: MIB,
            ws: 0,
            name: &name,
        });
        let prev = rows.iter().map(|p| (p.key, 0)).collect();
        let mut reading = Reading::default();
        Detail::default().fill(&mut reading, &rows, &prev, Some(100));
        assert!(
            reading
                .branches
                .unwrap()
                .contains("app.exe #1 → app.exe #2 → app.exe #3~6.00~3~3")
        );
        rows[0].key.1 = 8;
        let index = rows.iter().map(|p| (p.key.0, p)).collect();
        assert_eq!(chain(&rows[2], &index).len(), 2);
    }
}
