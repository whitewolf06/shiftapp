//! Windows telemetry. No handles to games, WMI polling or calls into WSL.
mod cores;
mod detail;
mod leaders;
mod outside;
pub(super) use outside::Rules;
pub(crate) mod snapshot;
pub(crate) mod wsl;

use snapshot::{Process, Snapshot};
use std::collections::HashMap;
use windows::Win32::{
    Foundation::FILETIME,
    System::{
        ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION},
        Threading::GetSystemTimes,
    },
    UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
};

const MIB: u64 = 1 << 20;
type Identity = (u32, u64);

#[derive(Debug, Clone, Default, serde::Serialize)]
pub(crate) struct Reading {
    pub cpu_pct: Option<f64>,
    pub ram_available_mib: Option<u64>,
    pub ram_total_mib: Option<u64>,
    pub commit_free_mib: Option<u64>,
    pub wsl_cpu_pct: Option<f64>,
    pub wsl_ws_mib: Option<u64>,
    pub group_alive: Option<u32>,
    pub group_cpu_pct: Option<f64>,
    pub group_ws_mib: Option<u64>,
    pub node_count: Option<u32>,
    pub node_cpu_pct: Option<f64>,
    pub node_ws_mib: Option<u64>,
    pub foreground_pid: Option<u32>,
    pub foreground_creation: Option<u64>,
    pub foreground_exe: Option<String>,
    pub foreground_cpu_pct: Option<f64>,
    pub foreground_ws_mib: Option<u64>,
    pub top_cpu: Option<String>,
    pub cores: Option<String>,
    pub branches: Option<String>,
    pub growth: Option<String>,
    pub outside: Option<String>,
}

#[derive(Default)]
pub(super) struct Sensors {
    buffer: Snapshot,
    cores: cores::Cores,
    detail: detail::Detail,
    previous: Option<(u64, u64)>,
    ticks: HashMap<Identity, u64>,
}

impl Sensors {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn sample(&mut self, ctx: &super::Context) -> Reading {
        let mut reading = Reading::default();
        memory(&mut reading);
        reading.cores = self.cores.sample();
        let now = times();
        let interval = std::mem::replace(&mut self.previous, now).zip(now);
        let total = interval.and_then(|(before, after)| {
            let capacity = after.0.checked_sub(before.0)?;
            let idle = after.1.checked_sub(before.1)?;
            reading.cpu_pct = percent(capacity.saturating_sub(idle), Some(capacity));
            Some(capacity)
        });
        let active = foreground();
        if let Some(processes) = self.buffer.read() {
            self.detail
                .fill(&mut reading, &processes, &self.ticks, total);
            if let Some(rules) = &ctx.rules {
                reading.outside = outside::report(
                    &processes,
                    &self.ticks,
                    total,
                    active,
                    rules,
                    &mut self.detail,
                );
            }
            reading.processes(&processes, &ctx.members, active, &mut self.ticks, total);
        } else {
            self.ticks.clear();
        }
        reading
    }
}

fn percent(ticks: u64, capacity: Option<u64>) -> Option<f64> {
    let total = capacity.filter(|v| *v > 0)?;
    Some((ticks.min(total) as f64 * 10_000.0 / total as f64).round() / 100.0)
}

fn times() -> Option<(u64, u64)> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: independent writable FILETIMEs live through the synchronous query.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    Some((ticks(kernel).checked_add(ticks(user))?, ticks(idle)))
}

fn memory(reading: &mut Reading) {
    let mut m = PERFORMANCE_INFORMATION::default();
    // SAFETY: cb is the exact size of the initialized writable structure.
    if unsafe { GetPerformanceInfo(&mut m, size_of::<PERFORMANCE_INFORMATION>() as u32) }.is_ok() {
        let mib = |pages: usize| {
            (pages as u64)
                .checked_mul(m.PageSize as u64)
                .map(|n| n / MIB)
        };
        reading.ram_total_mib = mib(m.PhysicalTotal);
        reading.ram_available_mib = mib(m.PhysicalAvailable);
        reading.commit_free_mib = m.CommitLimit.checked_sub(m.CommitTotal).and_then(mib);
    }
}

fn foreground() -> Option<u32> {
    let mut pid = 0;
    // SAFETY: the HWND is borrowed, not owned. An invalidated window can fail
    // the query, leaving a zero PID. No title or window content is requested.
    unsafe {
        let hwnd = GetForegroundWindow();
        if !hwnd.is_invalid() {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
    }
    (pid != 0).then_some(pid)
}

fn matches_name(name: &[u16], ascii: &[u8]) -> bool {
    name.len() == ascii.len()
        && name
            .iter()
            .zip(ascii)
            .all(|(&a, b)| u8::try_from(a).is_ok_and(|a| a.eq_ignore_ascii_case(b)))
}

fn safe_name(name: &[u16]) -> Option<String> {
    if name.is_empty() || name.len() > 64 {
        return None;
    }
    let text = String::from_utf16(name).ok()?;
    let safe = text.as_bytes()[0].is_ascii_alphanumeric()
        && text
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._ -".contains(&c));
    safe.then_some(text)
}

#[derive(Default)]
struct Sum {
    count: u32,
    cpu: u64,
    partial: bool,
    bytes: u64,
}

impl Sum {
    fn add(&mut self, bytes: u64, delta: Option<u64>) {
        self.count += 1;
        self.bytes = self.bytes.saturating_add(bytes);
        self.partial |= delta.is_none();
        self.cpu = self.cpu.saturating_add(delta.unwrap_or_default());
    }

    fn pct(&self, capacity: Option<u64>) -> Option<f64> {
        percent(
            self.cpu,
            capacity.filter(|_| self.count != 0 && !self.partial),
        )
    }
}

impl Reading {
    fn processes(
        &mut self,
        processes: &[Process<'_>],
        group: &[Identity],
        active: Option<u32>,
        previous: &mut HashMap<Identity, u64>,
        capacity: Option<u64>,
    ) {
        let session = processes
            .iter()
            .find(|p| p.key.0 == std::process::id())
            .map(|p| p.session);
        let mut selected = Sum::default();
        let mut wsl = Sum::default();
        let mut nodes = Sum::default();
        let mut current = HashMap::with_capacity(previous.len());
        let mut leaders = leaders::Leaders::default();
        for p in processes {
            let vm = wsl::is_vm(p.name);
            let local = Some(p.session) == session;
            let visible = local || p.session == 0;
            let member = group.contains(&p.key);
            if !visible && !vm && !member {
                continue;
            }
            current.insert(p.key, p.ticks);
            let delta = previous
                .get(&p.key)
                .and_then(|old| p.ticks.checked_sub(*old));
            if visible && let Some(used) = delta {
                leaders.observe(p.key.0, p.name, used);
            }
            if vm {
                wsl.add(p.ws, delta);
            }
            if local && matches_name(p.name, b"node.exe") {
                nodes.add(p.ws, delta);
            }
            if member {
                selected.add(p.ws, delta);
            }
            if local && Some(p.key.0) == active {
                self.foreground_pid = Some(p.key.0);
                self.foreground_creation = Some(p.key.1);
                self.foreground_exe = safe_name(p.name);
                self.foreground_ws_mib = Some(p.ws / MIB);
                self.foreground_cpu_pct = delta.and_then(|used| percent(used, capacity));
            }
        }
        *previous = current;
        self.top_cpu = leaders.report(capacity);
        self.group_alive = Some(selected.count);
        self.group_cpu_pct = selected.pct(capacity);
        self.group_ws_mib = Some(selected.bytes / MIB);
        if session.is_some() {
            self.node_count = Some(nodes.count);
            self.node_cpu_pct = nodes.pct(capacity);
            self.node_ws_mib = Some(nodes.bytes / MIB);
        }
        self.wsl_cpu_pct = wsl.pct(capacity);
        self.wsl_ws_mib = (wsl.count > 0).then_some(wsl.bytes / MIB);
    }
}

#[cfg(test)]
mod tests;
