use super::{Command, Job, Operation, Packet, label};
use serde::Serialize;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const MAX_ACTIVE: usize = 32;
const MAX_WAITING: usize = 32;
const LEASE: Duration = Duration::from_secs(30 * 60);
const WAITING: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Load {
    pub cpu_percent: u32,
    pub free_mib: u64,
    pub cores: u32,
}

#[derive(Default)]
pub struct Budget {
    pub game: bool,
    pressure: bool,
    entries: Vec<Entry>,
}

struct Entry {
    owner: String,
    agent: String,
    task: Job,
    workers: u32,
    reason: &'static str,
    until: Instant,
}

impl Entry {
    fn decision(&self) -> &'static str {
        match self.workers {
            0 => "defer",
            n if n < self.task.workers => "limit",
            _ => "allow",
        }
    }
    fn response(&self, now: Instant) -> Value {
        let secs = self.until.saturating_duration_since(now).as_secs();
        json!({"job":self.task.job, "decision":self.decision(), "reason":self.reason,
               "workers":self.workers, "lease_seconds":if self.workers>0 {secs} else {0}})
    }
}

impl Budget {
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn protect(&mut self, active: bool) -> (usize, usize) {
        self.pressure = active;
        self.entries.retain(|e| e.until > Instant::now());
        (0, 0)
    }

    pub fn rows(&self, now: Instant) -> Vec<Value> {
        self.entries
            .iter()
            .filter(|e| e.until > now)
            .map(|e| {
                let mut row = e.response(now);
                row["project"] = json!(e.task.project);
                row["agent"] = json!(e.agent);
                row["operation"] = json!(e.task.operation);
                row["ram_mib"] = json!(e.task.ram_mib);
                row
            })
            .collect()
    }

    pub fn handle(
        &mut self,
        packet: &Packet,
        load: Option<Load>,
        now: Instant,
    ) -> Result<Value, &'static str> {
        if !label(&packet.owner) || !label(&packet.agent) {
            return Err("invalid_label");
        }
        self.entries.retain(|e| e.until > now);
        let mut answer = match &packet.command {
            Command::Status => json!({"load":load}),
            Command::Release { job } => {
                if !label(job) {
                    return Err("invalid_job");
                }
                let before = self.entries.len();
                self.entries
                    .retain(|e| e.owner != packet.owner || e.task.job != *job);
                json!({"job":job, "released":self.entries.len()!=before})
            }
            Command::Request { task } => self.admit(packet, task, load, now)?,
        };
        let (workers, ram) = self.reserved();
        answer["mode"] = json!(if self.game { "game" } else { "work" });
        answer["reserved_workers"] = json!(workers);
        answer["reserved_mib"] = json!(ram);
        Ok(answer)
    }

    fn reserved(&self) -> (u32, u64) {
        self.entries
            .iter()
            .filter(|e| e.workers > 0)
            .fold((0, 0), |(w, r), e| {
                (w + e.workers, r + u64::from(e.task.ram_mib))
            })
    }

    fn admit(
        &mut self,
        packet: &Packet,
        task: &Job,
        load: Option<Load>,
        now: Instant,
    ) -> Result<Value, &'static str> {
        if !task.valid() {
            return Err("invalid_job");
        }
        if let Some(i) = self
            .entries
            .iter()
            .position(|e| e.owner == packet.owner && e.task.job == task.job)
        {
            let old = &self.entries[i];
            if old.task != *task {
                return Err("job_id_conflict");
            }
            if old.workers > 0 {
                // Replaying a request must not authorise a fresh launch after entering game.
                if (self.game || self.pressure) && task.operation != Operation::Check {
                    let reason = if self.pressure { "overload" } else { "game" };
                    return Ok(json!({"decision":"defer","job":task.job,"reason":reason,
                        "workers":0,"lease_seconds":0,"existing_reservation":true}));
                }
                return Ok(old.response(now));
            }
            self.entries.remove(i);
        }
        let active = self.entries.iter().filter(|e| e.workers > 0).count();
        let (workers, reason) = if self.pressure && task.operation != Operation::Check {
            (0, "overload")
        } else if self.game && task.operation != Operation::Check {
            (0, "game")
        } else if active >= MAX_ACTIVE {
            (0, "capacity")
        } else if let Some(reading) = load {
            self.fit(task, reading)
        } else {
            (0, "unavailable")
        };
        if workers == 0
            && self.entries.len() - active >= MAX_WAITING
            && let Some(i) = self.entries.iter().position(|e| e.workers == 0)
        {
            self.entries.remove(i);
        }
        let row = Entry {
            owner: packet.owner.clone(),
            agent: packet.agent.clone(),
            task: task.clone(),
            workers,
            reason,
            until: now + if workers > 0 { LEASE } else { WAITING },
        };
        let result = row.response(now);
        self.entries.push(row);
        Ok(result)
    }

    fn fit(&self, task: &Job, load: Load) -> (u32, &'static str) {
        let (workers, mib) = self.reserved();
        let (target, free) = if self.game {
            (60u32, 4096)
        } else {
            (80u32, 2048)
        };
        if load.free_mib.saturating_sub(mib) < u64::from(task.ram_mib) + free {
            return (0, "ram");
        }
        // Budget an entire logical processor per worker, including unobserved starts.
        let available =
            (target.saturating_sub(load.cpu_percent) * load.cores / 100).saturating_sub(workers);
        if available >= task.workers {
            (task.workers, "fits")
        } else if available > 0
            && task.adjustable
            && matches!(task.operation, Operation::Test | Operation::Build)
        {
            (available, "cpu")
        } else {
            (0, "cpu")
        }
    }
}

#[cfg(test)]
mod tests;
