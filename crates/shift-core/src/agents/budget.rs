mod priority;
use super::{Command, Job, Operation, Packet, label};
use super::{channel, managed::Group};
use priority::QueuedJob;
use serde::Serialize;
use serde_json::{Value, json};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

pub const WORK_CPU_MIN: u32 = 70;
pub const WORK_CPU_MAX: u32 = 100;

pub struct Budget {
    pub game: bool,
    work_cpu_target: u32,
    pressure: bool,
    entries: Vec<Entry>,
    priority: Vec<QueuedJob>,
    queue_wake: Option<Box<dyn Fn() + Send>>,
}

struct Entry {
    ticket: Option<String>,
    group: Option<Group>,
    owner: String,
    agent: String,
    task: Job,
    workers: u32,
    reason: &'static str,
    requested_at_ms: u64,
    until: Instant,
    priority: bool,
}

impl Entry {
    fn activity(&self) -> (bool, bool) {
        let Some(group) = &self.group else {
            return (false, false);
        };
        let active = group.has_workload();
        (active, active && group.rate != 0)
    }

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

impl Default for Budget {
    fn default() -> Self {
        Self {
            game: false,
            work_cpu_target: WORK_CPU_MAX,
            pressure: false,
            entries: Vec::new(),
            priority: Vec::new(),
            queue_wake: None,
        }
    }
}

impl Budget {
    pub fn set_work_cpu_target(&mut self, target: u32) {
        self.work_cpu_target = target.clamp(WORK_CPU_MIN, WORK_CPU_MAX);
    }

    pub fn work_cpu_target(&self) -> u32 {
        self.work_cpu_target
    }

    pub fn clear(&mut self) {
        self.clear_priority();
        self.entries.clear();
    }

    pub fn protect(&mut self, active: bool) -> (usize, usize) {
        self.mitigate(active, false)
    }

    /// Watch blocks admissions without throttling existing work. The first
    /// automatic step permits twice the CPU of an emergency cap.
    pub fn mitigate(&mut self, active: bool, gentle: bool) -> (usize, usize) {
        self.pressure = active;
        let now = Instant::now();
        self.entries.retain(|e| e.until > now);
        // No OS query for unrestricted jobs when the system is calm.
        let groups: Vec<_> = self
            .entries
            .iter_mut()
            .filter_map(|e| e.group.as_mut())
            .filter(|g| if active { g.running() } else { g.rate != 0 })
            .collect();
        // Windows uses 1/100 of a percent, including child processes.
        let rate = if active {
            let per_job = if gentle { 1000 } else { 500 };
            (4 * per_job / groups.len().max(1) as u32).min(per_job)
        } else {
            0
        };
        let (mut limited, mut failed) = (0, 0);
        for group in groups {
            if group.set(rate).is_err() {
                failed += 1;
            } else if rate > 0 {
                limited += 1;
            }
        }
        (limited, failed)
    }

    pub fn watch(&mut self) -> (usize, usize) {
        let counts = self.protect(false);
        self.pressure = true;
        counts
    }

    pub fn rows(&self, now: Instant) -> Vec<Value> {
        self.entries
            .iter()
            .filter(|e| e.until > now && !e.priority)
            .map(|e| {
                let mut row = e.response(now);
                row["project"] = json!(e.task.project);
                row["requested_at_ms"] = json!(e.requested_at_ms);
                row["agent"] = json!(e.agent);
                row["operation"] = json!(e.task.operation);
                row["ram_mib"] = json!(e.task.ram_mib);
                let (running, limited) = e.activity();
                row["managed"] = json!(running);
                row["limited"] = json!(limited);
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
        self.tick_priority(load, now);
        self.entries.retain(|e| e.until > now);
        let mut answer = match &packet.command {
            Command::Status => json!({"load":load}),
            Command::Awake { .. } => return Err("unsupported"),
            Command::Bind { ticket } => self.bind(ticket)?,
            Command::Enqueue { task, pid } => {
                let result = self.enqueue(packet, task, *pid, now)?;
                self.tick_priority(load, now);
                result
            }
            Command::Claim => self.claim_priority(&packet.owner)?,
            Command::Finish { success } => self.complete_priority(&packet.owner, *success)?,
            Command::Release { job } => {
                if !label(job) {
                    return Err("invalid_job");
                }
                let entry = self
                    .entries
                    .iter()
                    .position(|e| !e.priority && e.owner == packet.owner && e.task.job == *job)
                    .map(|i| self.entries.remove(i));
                let cap = entry
                    .as_ref()
                    .and_then(|e| e.group.as_ref()?.lowest_rate)
                    .map(|rate| f64::from(rate) / 100.);
                json!({"job":job, "released":entry.is_some(),"lowest_cpu_cap_percent":cap})
            }
            Command::Request { task } => {
                let mut reply = self.admit(packet, task, load, now)?;
                if matches!(task.operation, Operation::Test | Operation::Build)
                    && reply["decision"] != "defer"
                {
                    let entry = self
                        .entries
                        .iter_mut()
                        .find(|e| e.owner == packet.owner && e.task.job == task.job)
                        .ok_or("missing_entry")?;
                    if entry.group.is_none() {
                        if entry.ticket.is_none() {
                            entry.ticket =
                                Some(channel::identifier().map_err(|_| "ticket_unavailable")?)
                        }
                        reply["ticket"] = json!(entry.ticket);
                    } else {
                        reply["managed"] = json!(true);
                    }
                }
                reply
            }
        };
        let (workers, ram) = self.reserved();
        answer["mode"] = json!(if self.game { "game" } else { "work" });
        answer["reserved_workers"] = json!(workers);
        answer["reserved_mib"] = json!(ram);
        Ok(answer)
    }

    fn bind(&mut self, ticket: &str) -> Result<Value, &'static str> {
        if self.pressure {
            return Err("overload");
        }
        if self.game {
            return Err("game");
        }
        let entry = self
            .entries
            .iter_mut()
            .find(|e| e.ticket.as_deref() == Some(ticket))
            .ok_or("expired_or_unknown_ticket")?;
        let id = channel::identifier().map_err(|_| "group_unavailable")?;
        entry.group = Some(Group::create(&id).map_err(|_| "group_unavailable")?);
        entry.ticket = None;
        Ok(json!({"group":id,"core":std::process::id(),"workers":entry.workers}))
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
        } else if self.priority_pending() && task.operation != Operation::Check {
            (0, "priority")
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
            group: None,
            ticket: None,
            owner: packet.owner.clone(),
            agent: packet.agent.clone(),
            task: task.clone(),
            workers,
            reason,
            requested_at_ms: requested_at_ms(),
            until: now + if workers > 0 { LEASE } else { WAITING },
            priority: false,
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
            (self.work_cpu_target, 2048)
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

fn requested_at_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests;
