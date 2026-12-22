//! Single-writer profile engine. No polling, background threads or implicit changes on drop.
mod journal;
mod outcome;
pub use outcome::{Outcome, Report};
mod process;
#[cfg(test)]
mod tests;
mod transition;

use std::{collections::HashSet, path::PathBuf};

use journal::{Journal, Phase};
use process::Process;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    pid: u32,
    creation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Priority {
    Normal,
    AboveNormal,
    BelowNormal,
    #[serde(skip)]
    Other,
}

impl Priority {
    fn can_lower(self) -> bool {
        matches!(self, Self::Normal | Self::AboveNormal)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Restore {
    Stale,
    Unchanged,
    ExternalChange,
    Set(Priority),
}

fn plan_restore(entry: Journal, current: Option<(Target, Priority)>) -> Restore {
    match current {
        Some((target, priority)) if target == entry.target => {
            if priority == entry.requested {
                // A crash can leave Prepared on disk after SetPriorityClass succeeded.
                Restore::Set(entry.original)
            } else if priority == entry.original && entry.phase == Phase::Prepared {
                Restore::Unchanged
            } else {
                Restore::ExternalChange
            }
        }
        _ => Restore::Stale,
    }
}

pub struct Engine {
    pub report: Report,
    dir: PathBuf,
    selected: Vec<Target>,
    suspended: Option<Vec<Target>>,
    // Entries stay pending until the last durable update, including after cleanup errors.
    pending: Vec<Journal>,
    // Completed records that could not yet be removed from disk. Never replay them in memory.
    cleanup: Vec<Target>,
}

impl Engine {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            report: Report::default(),
            selected: Vec::new(),
            suspended: None,
            pending: Vec::new(),
            cleanup: Vec::new(),
        }
    }

    /// Only change the selection source after verifying that no recovery is pending.
    pub fn use_automatic_only(&mut self, on: bool) {
        debug_assert!(!self.active());
        if on && self.suspended.is_none() {
            self.suspended = Some(std::mem::take(&mut self.selected));
        } else if !on && let Some(saved) = self.suspended.take() {
            self.selected = saved;
        }
    }

    pub fn active(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// A selection or a prepared journal entry alone does not prove a change.
    pub fn applied_identities(&self) -> Vec<(u32, u64)> {
        self.pending
            .iter()
            .filter(|e| e.phase == Phase::Applied && !self.cleanup.contains(&e.target))
            .map(|e| (e.target.pid, e.target.creation))
            .collect()
    }

    pub fn target(&self) -> Option<u32> {
        self.selected.first().map(|target| target.pid)
    }

    pub fn targets(&self) -> Vec<u32> {
        self.selected.iter().map(|target| target.pid).collect()
    }

    pub fn identities(&self) -> Vec<(u32, u64)> {
        self.selected
            .iter()
            .map(|target| (target.pid, target.creation))
            .collect()
    }

    pub fn clear_selection(&mut self) -> Result<(), String> {
        if self.active() {
            return Err("Сначала верните профиль «Работа».".into());
        }
        self.selected.clear();
        Ok(())
    }

    pub fn forget_exited(&mut self, pid: u32, creation: u64) {
        if !self.active() {
            for group in self.suspended.iter_mut().chain([&mut self.selected]) {
                group.retain(|t| (t.pid, t.creation) != (pid, creation));
            }
        }
    }

    pub fn recover(&mut self) -> Result<(), String> {
        if !self.active() {
            self.pending = journal::load(&self.dir)?;
            if self.active() {
                self.selected = self.pending.iter().map(|entry| entry.target).collect();
            }
        }
        self.work()
    }

    pub fn select(&mut self, pid: u32) -> Result<(), String> {
        self.require_work()?;
        self.selected = vec![checked_target(pid, None)?];
        Ok(())
    }

    pub fn select_checked(&mut self, pid: u32, creation: u64) -> Result<(), String> {
        self.select_group(&[(pid, creation)])
    }

    /// Accept the exact snapshot or keep the previous selection. Never discover replacements.
    pub fn select_group(&mut self, members: &[(u32, u64)]) -> Result<(), String> {
        self.select_and_save(members, || Ok(()))
    }

    pub fn select_and_save(
        &mut self,
        members: &[(u32, u64)],
        save: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        self.require_work()?;
        if members.is_empty() {
            return Err("Выберите хотя бы один процесс.".into());
        }
        let mut pids = HashSet::new();
        let mut selected = Vec::with_capacity(members.len());
        for &(pid, creation) in members {
            if !pids.insert(pid) {
                return Err(format!(
                    "PID {pid} указан дважды. Проверьте список процессов."
                ));
            }
            selected.push(checked_target(pid, Some(creation))?);
        }
        save()?;
        self.selected = selected;
        Ok(())
    }

    /// A pending or unreadable recovery journal also blocks irreversible actions.
    pub fn require_work(&self) -> Result<(), String> {
        if self.active() || !journal::load(&self.dir)?.is_empty() {
            return Err("Сначала верните профиль «Работа».".into());
        }
        Ok(())
    }
}

fn checked_target(pid: u32, creation: Option<u64>) -> Result<Target, String> {
    let process = Process::open(pid, false)?.ok_or_else(|| stale(pid))?;
    if creation.is_some_and(|time| time != process.target.creation) {
        return Err(stale(pid));
    }
    if !process.priority()?.can_lower() {
        return Err(unsupported(pid));
    }
    Ok(process.target)
}

fn stale(pid: u32) -> String {
    format!("Процесс с PID {pid} завершился или перезапустился. Выберите процесс заново.")
}

fn unsupported(pid: u32) -> String {
    format!("Для PID {pid} можно снизить только обычный приоритет или приоритет выше обычного.")
}
