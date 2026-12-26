use super::*;
use crate::agents::queue_signal::{ProcessWatch, Signal, WAIT_MILLIS};
use serde::Serialize;
mod presentation;

const MAX_PENDING: usize = 8;
const MAX_ROWS: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Waiting,
    Ready,
    Running,
    Done,
    Failed,
    Cancelled,
    Expired,
}

impl Phase {
    fn pending(self) -> bool {
        matches!(self, Self::Waiting | Self::Ready)
    }
    fn live(self) -> bool {
        self.pending() || self == Self::Running
    }
}

pub(super) struct QueuedJob {
    id: String,
    owner: String,
    task: Job,
    phase: Phase,
    reason: &'static str,
    enqueued: Instant,
    finished: Option<Instant>,
    requested_at_ms: u64,
    notice: bool,
    runner: Option<(Signal, ProcessWatch)>,
}

impl Budget {
    pub fn has_live_priority(&self) -> bool {
        self.priority.iter().any(|row| row.phase.live())
    }

    pub(super) fn priority_pending(&self) -> bool {
        self.priority.iter().any(|row| row.phase.pending())
    }

    pub(super) fn enqueue(
        &mut self,
        packet: &Packet,
        task: &Job,
        pid: u32,
        now: Instant,
    ) -> Result<Value, &'static str> {
        if !task.valid()
            || !matches!(task.operation, Operation::Build | Operation::Test)
            || task.adjustable
        {
            return Err("invalid_priority_job");
        }
        if self.priority.iter().any(|row| {
            row.owner == packet.owner
                || (row.task.project == task.project && row.task.job == task.job)
        }) || self.entries.iter().any(|entry| {
            entry.owner == packet.owner
                || (entry.workers > 0
                    && entry.task.project == task.project
                    && entry.task.job == task.job)
        }) {
            return Err("duplicate_priority_job");
        }
        if self.priority.iter().filter(|row| row.phase.live()).count() >= MAX_PENDING {
            return Err("priority_queue_full");
        }
        let signal = Signal::open(&packet.owner).map_err(|_| "priority_signal_unavailable")?;
        let process = ProcessWatch::open(pid).map_err(|_| "priority_runner_unavailable")?;
        let id = channel::identifier().map_err(|_| "priority_id_unavailable")?;
        if self.priority.len() >= MAX_ROWS
            && let Some((oldest, _)) = self
                .priority
                .iter()
                .enumerate()
                .filter(|(_, row)| !row.phase.live())
                .min_by_key(|(_, row)| row.finished)
        {
            self.priority.remove(oldest);
        }
        self.priority.push(QueuedJob {
            id,
            owner: packet.owner.clone(),
            task: task.clone(),
            phase: Phase::Waiting,
            reason: if self.has_live_priority() {
                "priority"
            } else {
                "unavailable"
            },
            enqueued: now,
            finished: None,
            requested_at_ms: requested_at_ms(),
            notice: false,
            runner: Some((signal, process)),
        });
        Ok(json!({"core":std::process::id()}))
    }

    pub fn tick_priority(&mut self, load: Option<Load>, now: Instant) {
        for index in 0..self.priority.len() {
            let row = &self.priority[index];
            if let Some((_, runner)) = &row.runner {
                if runner.exited() {
                    self.finish_priority(index, Phase::Failed, "runner_gone");
                } else if row.phase.pending()
                    && now.saturating_duration_since(row.enqueued).as_millis()
                        >= u128::from(WAIT_MILLIS)
                {
                    self.finish_priority(index, Phase::Expired, "wait_expired");
                } else if row.phase == Phase::Running {
                    // A live local runner keeps its reservation until it reports completion.
                    if let Some(entry) = self
                        .entries
                        .iter_mut()
                        .find(|entry| entry.owner == row.owner)
                    {
                        entry.until = now + LEASE;
                    }
                }
            }
        }
        let Some(load) = load else { return };
        self.entries.retain(|entry| entry.until > now);
        if self
            .priority
            .iter()
            .any(|row| matches!(row.phase, Phase::Ready | Phase::Running))
        {
            return;
        }
        let Some(index) = self
            .priority
            .iter()
            .position(|row| row.phase == Phase::Waiting)
        else {
            return;
        };
        let (workers, reason) = if self.pressure {
            (0, "overload")
        } else if self.game {
            (0, "game")
        } else if self
            .entries
            .iter()
            .filter(|entry| entry.workers > 0)
            .count()
            >= MAX_ACTIVE
        {
            (0, "capacity")
        } else {
            self.fit(&self.priority[index].task, load)
        };
        let row = &mut self.priority[index];
        row.reason = reason;
        if workers == 0 {
            return;
        }
        let Some(ticket) = channel::identifier().ok() else {
            self.finish_priority(index, Phase::Failed, "ticket_unavailable");
            return;
        };
        self.entries.push(Entry {
            owner: row.owner.clone(),
            agent: "priority-runner".into(),
            task: row.task.clone(),
            workers,
            ticket: Some(ticket),
            group: None,
            reason,
            requested_at_ms: row.requested_at_ms,
            until: now + LEASE,
            priority: true,
        });
        row.phase = Phase::Ready;
        if let Some((signal, _)) = &row.runner {
            signal.wake();
        }
    }

    pub(super) fn claim_priority(&mut self, owner: &str) -> Result<Value, &'static str> {
        let index = self
            .priority
            .iter()
            .position(|row| row.owner == owner)
            .ok_or("priority_job_missing")?;
        match self.priority[index].phase {
            Phase::Waiting => return Ok(json!({"wait":true})),
            Phase::Ready => {}
            _ => return Err(self.priority[index].reason),
        }
        if self.game || self.pressure {
            self.entries.retain(|entry| entry.owner != owner);
            let row = &mut self.priority[index];
            row.phase = Phase::Waiting;
            row.reason = if self.pressure { "overload" } else { "game" };
            return Ok(json!({"wait":true}));
        }
        let ticket = self
            .entries
            .iter()
            .find(|entry| entry.owner == owner)
            .and_then(|entry| entry.ticket.clone());
        let result = ticket
            .ok_or("expired_or_unknown_ticket")
            .and_then(|ticket| self.bind(&ticket));
        match result {
            Ok(response) => {
                self.priority[index].phase = Phase::Running;
                self.priority[index].reason = "running";
                Ok(response)
            }
            Err(reason) => {
                self.finish_priority(index, Phase::Failed, reason);
                Err(reason)
            }
        }
    }

    pub fn cancel_priority(&mut self, id: &str) -> bool {
        let Some(index) = self
            .priority
            .iter()
            .position(|row| row.id == id && row.phase.pending())
        else {
            return false;
        };
        self.finish_priority(index, Phase::Cancelled, "cancelled");
        true
    }

    pub(super) fn complete_priority(
        &mut self,
        owner: &str,
        success: bool,
    ) -> Result<Value, &'static str> {
        let index = self
            .priority
            .iter()
            .position(|row| row.owner == owner && row.phase == Phase::Running)
            .ok_or("priority_job_not_running")?;
        let (phase, reason) = if success {
            (Phase::Done, "done")
        } else {
            (Phase::Failed, "command_failed")
        };
        self.finish_priority(index, phase, reason);
        Ok(json!({"finished":true}))
    }

    pub(super) fn clear_priority(&mut self) {
        for index in 0..self.priority.len() {
            if self.priority[index].phase == Phase::Running {
                // Disabling the integration cannot stop a command that already started.
                self.finish_priority(index, Phase::Failed, "detached");
            } else if self.priority[index].phase.pending() {
                self.finish_priority(index, Phase::Cancelled, "disabled");
            }
        }
    }

    fn finish_priority(&mut self, index: usize, phase: Phase, reason: &'static str) {
        let row = &mut self.priority[index];
        self.entries.retain(|entry| entry.owner != row.owner);
        row.phase = phase;
        row.finished = Some(Instant::now());
        row.reason = reason;
        if !matches!(reason, "disabled" | "detached") {
            row.notice = true;
            if let Some(wake) = &self.queue_wake {
                wake();
            }
        }
        if let Some((signal, _)) = row.runner.take() {
            signal.wake();
        }
    }
}

#[cfg(test)]
mod tests;
