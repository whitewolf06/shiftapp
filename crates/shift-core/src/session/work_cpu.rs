use super::{Session, settings};
use serde::{Deserialize, Serialize};
use shift_core::agents::{WORK_CPU_MAX, WORK_CPU_MIN};

const FILE: &str = "work-cpu-v1.json";
const STEP: u32 = 3;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub(super) struct Policy {
    target: u32,
    last_feedback_ms: Option<u64>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            target: WORK_CPU_MAX,
            last_feedback_ms: None,
        }
    }
}

impl Policy {
    fn with_feedback(self, id: u64, sustained_cpu: bool) -> Option<Self> {
        if self.last_feedback_ms.is_some_and(|previous| id <= previous) {
            return None;
        }
        Some(Self {
            target: if sustained_cpu {
                self.target.saturating_sub(STEP).max(WORK_CPU_MIN)
            } else {
                self.target
            },
            last_feedback_ms: Some(id),
        })
    }

    fn validate(self) -> Result<Self, String> {
        if !(WORK_CPU_MIN..=WORK_CPU_MAX).contains(&self.target) {
            return Err("Порог CPU должен быть от 70 до 100%.".into());
        }
        Ok(self)
    }
}

impl Session {
    pub(super) fn load_work_cpu(&mut self) -> Result<(), String> {
        let policy: Policy = settings::load(&self.dir, FILE)?;
        self.apply_work_cpu(policy.validate()?);
        Ok(())
    }

    pub(super) fn set_work_cpu(&mut self, target: u32) -> Result<(), String> {
        self.save_work_cpu(Policy {
            target,
            ..self.work_cpu
        })
    }

    pub(super) fn report_work_lag(&mut self, id: u64) -> Result<(), String> {
        if let Some(mut feedback) = self.agents.view.lag_feedback(id)
            && let Some(policy) = self.work_cpu.with_feedback(id, feedback.sustained_cpu)
        {
            feedback.cpu_target = (policy.target != self.work_cpu.target).then_some(policy.target);
            self.save_work_cpu(policy)?;
            self.agents.view.record_lag_feedback(id, feedback);
        }
        Ok(())
    }

    fn save_work_cpu(&mut self, policy: Policy) -> Result<(), String> {
        let policy = policy.validate()?;
        settings::store(&self.dir, FILE, &policy)?;
        self.apply_work_cpu(policy);
        Ok(())
    }

    fn apply_work_cpu(&mut self, policy: Policy) {
        self.work_cpu = policy;
        self.agents.view.set_work_cpu_target(policy.target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_episode_reduces_target_once_down_to_the_floor() {
        let unchanged = Policy::default().with_feedback(1, false).unwrap();
        assert_eq!(unchanged.target, 100);
        let first = unchanged.with_feedback(2, true).unwrap();
        assert_eq!(first.target, 97);
        assert!(first.with_feedback(2, true).is_none());
        assert!(first.with_feedback(1, true).is_none());
        let last = (3..15).fold(first, |policy, id| policy.with_feedback(id, true).unwrap());
        assert_eq!(last.target, WORK_CPU_MIN);
    }
}
