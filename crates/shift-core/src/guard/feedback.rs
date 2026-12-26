use super::{Incident, Sample};
use serde::{Deserialize, Serialize};

const WINDOW_MS: u64 = 8_000;
const CPU_SAMPLES: usize = 3;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct LagFeedback {
    pub signals: [bool; 4],
    pub sustained_cpu: bool,
    pub cpu_target: Option<u32>,
}

impl LagFeedback {
    pub(super) fn assess(row: &Incident) -> Self {
        let before = row
            .trace
            .iter()
            .filter(|point| point.at_ms < row.at_ms && row.at_ms - point.at_ms <= WINDOW_MS);
        let mut signals = row.sample.signals(row.game);
        let mut consecutive = 0;
        for sample in before.map(|point| point.sample) {
            let signs = sample.signals(row.game);
            for (seen, present) in signals.iter_mut().zip(signs) {
                *seen |= present;
            }
            consecutive = if cpu_pressure_with_readings(sample) {
                consecutive + 1
            } else {
                0
            };
        }
        let sustained_cpu = !row.game
            && consecutive >= CPU_SAMPLES
            && cpu_pressure_with_readings(row.sample)
            && !signals[1]
            && !signals[2];
        Self {
            signals,
            sustained_cpu,
            cpu_target: None,
        }
    }
}

fn cpu_pressure_with_readings(sample: Sample) -> bool {
    let [cpu, ram, disk, _] = sample.signals(false);
    cpu && !ram && !disk && sample.free_mib.is_some() && sample.disk.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::{
        Disk, Stage,
        history::{Outcome, Point},
        pressure::Cause,
    };

    const BUSY_CPU: Sample = Sample {
        cpu: Some(97),
        free_mib: Some(8192),
        disk: Some(Disk {
            busy: 10,
            queue: 0.1,
            read_ms: Some(1.),
            write_ms: Some(1.),
        }),
        lag_ms: Some(450),
    };

    fn incident(samples: &[Sample]) -> Incident {
        Incident {
            at_ms: 10_000,
            game: false,
            cause: Cause::Manual,
            stage: Stage::Limited,
            sample: BUSY_CPU,
            limited: 0,
            failed: 0,
            end_ms: None,
            outcome: Outcome::Active,
            trace: samples
                .iter()
                .enumerate()
                .map(|(i, &sample)| Point {
                    at_ms: 3000 + i as u64 * 2000,
                    sample,
                })
                .collect(),
            signals: BUSY_CPU.signals(false),
            feedback: None,
        }
    }

    #[test]
    fn lag_feedback_requires_sustained_cpu_with_memory_and_disk_readings() {
        assert!(LagFeedback::assess(&incident(&[BUSY_CPU; 3])).sustained_cpu);
        assert!(!LagFeedback::assess(&incident(&[BUSY_CPU; 2])).sustained_cpu);
        assert!(
            !LagFeedback::assess(&incident(
                &[Sample {
                    disk: None,
                    ..BUSY_CPU
                }; 3]
            ))
            .sustained_cpu
        );
    }

    #[test]
    fn lag_feedback_sees_ram_and_disk_before_reset_even_if_snapshot_is_clear() {
        let delayed_disk = Disk {
            busy: 96,
            queue: 3.,
            ..BUSY_CPU.disk.unwrap()
        };
        let competing = Sample {
            disk: Some(delayed_disk),
            free_mib: Some(1000),
            ..BUSY_CPU
        };
        let row = incident(&[competing, BUSY_CPU, BUSY_CPU, BUSY_CPU]);
        let feedback = LagFeedback::assess(&row);
        assert_eq!(feedback.signals, [true; 4]);
        assert!(!feedback.sustained_cpu);
    }
}
