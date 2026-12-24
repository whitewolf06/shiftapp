//! On-demand review. Observations are hints, never authority to terminate a process.
#[cfg(test)]
mod live_tests;
mod parent;
#[cfg(test)]
mod tests;

use crate::{
    projects,
    targets::Candidate,
    tcp::{self, Network},
};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

const MIN_AGE_SECONDS: u64 = 6 * 3600;
const LARGE_BYTES: u64 = 1_000_000_000;
const MAX_CPU: f64 = 1.0;
const FILETIME_UNIX_EPOCH: u64 = 116_444_736_000_000_000;

#[derive(Debug, Clone, serde::Serialize)]
pub struct Finding {
    pub pid: u32,
    pub creation: u64,
    pub project: String,
    pub root: Option<PathBuf>,
    pub parent_pid: u32,
    pub ports: Vec<u16>,
    pub age_seconds: u64,
    pub cpu_percent: f64,
    pub private_bytes: Option<u64>,
    pub working_set: Option<u64>,
    pub orphan: bool,
    pub agent_worktree: bool,
    pub large_private: bool,
}

impl Finding {
    pub fn port_text(&self) -> String {
        self.ports
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }
    pub fn memory_text(&self) -> String {
        let size = |n: Option<u64>| match n {
            Some(bytes) if bytes >= LARGE_BYTES => format!("{:.2} ГБ", bytes as f64 / 1e9),
            Some(bytes) => format!("{:.1} МБ", bytes as f64 / 1e6),
            None => "—".into(),
        };
        format!(
            "Выделено {} · в ОЗУ {}",
            size(self.private_bytes),
            size(self.working_set)
        )
    }
}

fn age_seconds(now: SystemTime, creation: u64) -> Option<u64> {
    let elapsed = now.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    let ticks = u64::try_from(elapsed.as_nanos() / 100)
        .ok()?
        .checked_add(FILETIME_UNIX_EPOCH)?;
    Some(ticks.checked_sub(creation)? / 10_000_000)
}

pub(crate) fn worktree(root: &Path) -> bool {
    root.ancestors().skip(1).any(|dir| {
        dir.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("worktrees"))
            && dir
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name.eq_ignore_ascii_case(".codex"))
    })
}

fn quiet_ports<'a>(first: &Network, last: &'a Network) -> Option<&'a [u16]> {
    (first.connections == 0
        && last.connections == 0
        && !last.ports.is_empty()
        && first.ports == last.ports)
        .then_some(&last.ports)
}

fn classify(
    process: &Candidate,
    project: &str,
    root: Option<&Path>,
    age: u64,
    orphan: bool,
    ports: &[u16],
    min_age: u64,
) -> Option<Finding> {
    let cpu = process.cpu_percent?;
    if !process.name.eq_ignore_ascii_case("node.exe")
        || age < min_age
        || ports.is_empty()
        || !(0.0..=MAX_CPU).contains(&cpu)
    {
        return None;
    }
    let agent_worktree = root.is_some_and(worktree);
    let large_private = process.private_bytes.is_some_and(|n| n >= LARGE_BYTES);
    if !orphan && !agent_worktree && !large_private {
        return None;
    }
    Some(Finding {
        pid: process.pid,
        creation: process.creation,
        project: project.to_owned(),
        root: root.map(Path::to_owned),
        parent_pid: process.parent_pid,
        ports: ports.to_vec(),
        age_seconds: age,
        cpu_percent: cpu,
        private_bytes: process.private_bytes,
        working_set: process.working_set,
        orphan,
        agent_worktree,
        large_private,
    })
}

pub fn scan() -> Result<Vec<Finding>, String> {
    scan_with_min_age(MIN_AGE_SECONDS)
}

fn scan_with_min_age(min_age: u64) -> Result<Vec<Finding>, String> {
    let first = tcp::snapshot()?;
    let projects = projects::snapshot()?;
    let last = tcp::snapshot()?;
    let now = SystemTime::now();
    let mut found = Vec::new();
    for group in projects {
        for item in &group.members {
            let (Some(start), Some(end)) = (first.get(&item.pid), last.get(&item.pid)) else {
                continue;
            };
            let Some(ports) = quiet_ports(start, end) else {
                continue;
            };
            let Some(age) = age_seconds(now, item.creation) else {
                continue;
            };
            if let Some(finding) = classify(
                item,
                &group.name,
                group.root.as_deref(),
                age,
                parent::missing(item.parent_pid, item.creation),
                ports,
                min_age,
            ) {
                found.push(finding)
            }
        }
    }
    found.sort_by_key(|p| (std::cmp::Reverse(p.private_bytes), p.pid));
    Ok(found)
}
