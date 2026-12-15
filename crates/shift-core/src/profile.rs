//! Single-writer profile engine. No polling, background threads or implicit changes on drop.
mod journal;
mod process;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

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
    dir: PathBuf,
    selected: Option<Target>,
    // Includes transitions awaiting verification or cleanup after an error.
    pending: Option<Journal>,
}

impl Engine {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            selected: None,
            pending: None,
        }
    }

    pub fn active(&self) -> bool {
        self.pending.is_some()
    }

    pub fn target(&self) -> Option<u32> {
        self.selected.map(|target| target.pid)
    }

    pub fn recover(&mut self) -> Result<(), String> {
        if self.pending.is_none()
            && let Some(entry) = journal::load(&self.dir)?
        {
            self.selected = Some(entry.target);
            self.pending = Some(entry);
        }
        self.work()
    }

    pub fn select(&mut self, pid: u32) -> Result<(), String> {
        self.choose(pid, None)
    }

    pub fn select_checked(&mut self, pid: u32, creation: u64) -> Result<(), String> {
        self.choose(pid, Some(creation))
    }

    fn choose(&mut self, pid: u32, creation: Option<u64>) -> Result<(), String> {
        if self.active() || journal::load(&self.dir)?.is_some() {
            return Err("Сначала верните профиль «Работа» для предыдущего процесса.".into());
        }
        let process = Process::open(pid, false)?.ok_or_else(|| stale(pid))?;
        if creation.is_some_and(|time| time != process.target.creation) {
            return Err(stale(pid));
        }
        if !process.priority()?.can_lower() {
            return Err(unsupported(pid));
        }
        self.selected = Some(process.target);
        Ok(())
    }

    pub fn game(&mut self) -> Result<(), String> {
        let target = self.selected.ok_or("Сначала выберите процесс.")?;
        let pid = target.pid;
        let Some(process) = Process::open(pid, true)?.filter(|p| p.target == target) else {
            return self.skip_stale(pid);
        };
        let current = process.priority()?;
        if let Some(entry) = self.pending {
            if current != entry.requested {
                return self.skip_changed(pid);
            }
            return self.mark_applied(entry);
        }
        if !current.can_lower() {
            return Err(unsupported(pid));
        }
        let entry = Journal::prepare(target, current);
        // Initial publication fails if another recovery record already exists.
        journal::save(&self.dir, entry)?;
        self.pending = Some(entry);
        if process.priority()? != current {
            return self.skip_changed(pid);
        }
        process.set_and_verify(entry.requested)?;
        self.mark_applied(entry)
    }

    fn mark_applied(&mut self, mut entry: Journal) -> Result<(), String> {
        if entry.phase == Phase::Prepared {
            entry.phase = Phase::Applied;
            journal::save(&self.dir, entry)
                .map_err(|err| format!("Приоритет PID {} снижен. {err}", entry.target.pid))?;
            self.pending = Some(entry);
        }
        Ok(())
    }

    pub fn work(&mut self) -> Result<(), String> {
        let Some(entry) = self.pending else {
            return Ok(());
        };
        let pid = entry.target.pid;
        let process = Process::open(pid, true)?;
        let current = match &process {
            Some(p) => Some((p.target, p.priority()?)),
            None => None,
        };
        match plan_restore(entry, current) {
            Restore::Stale => return self.skip_stale(pid),
            Restore::ExternalChange => return self.skip_changed(pid),
            Restore::Unchanged => {}
            Restore::Set(original) => {
                let process = process.ok_or_else(|| stale(pid))?;
                process.set_and_verify(original)?;
            }
        }
        self.clear()
    }

    fn clear(&mut self) -> Result<(), String> {
        if self.pending.is_some() {
            journal::remove(&self.dir)?;
            self.pending = None;
        }
        Ok(())
    }

    fn skip_stale(&mut self, pid: u32) -> Result<(), String> {
        self.clear()?;
        self.selected = None;
        Err(stale(pid))
    }

    fn skip_changed(&mut self, pid: u32) -> Result<(), String> {
        self.clear()?;
        Err(format!(
            "Приоритет процесса с PID {pid} уже изменился. Оставили его как есть."
        ))
    }
}

fn stale(pid: u32) -> String {
    format!("Процесс с PID {pid} завершился или перезапустился. Выберите процесс заново.")
}

fn unsupported(pid: u32) -> String {
    format!("Для PID {pid} можно снизить только обычный приоритет или приоритет выше обычного.")
}
