use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Disk {
    pub busy: u32,
    pub queue: f64,
    pub read_ms: Option<f64>,
    pub write_ms: Option<f64>,
}

impl Disk {
    fn latency(self) -> f64 {
        self.read_ms
            .unwrap_or_default()
            .max(self.write_ms.unwrap_or_default())
    }
    fn stalled(self) -> bool {
        (self.busy >= 95 && self.queue >= 2.)
            || (self.latency() >= 50. && (self.busy >= 85 || self.queue >= 1.))
    }
    fn calm(self) -> bool {
        self.latency() < 25. && (self.busy < 85 || self.queue < 1.)
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Sample {
    pub cpu: Option<u32>,
    pub free_mib: Option<u64>,
    pub disk: Option<Disk>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Cpu,
    Ram,
    Disk,
}

impl Cause {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Ram => "ОЗУ",
            Self::Disk => "Диск C:",
        }
    }
}

#[derive(Default)]
pub struct Detector {
    pub active: Option<Cause>,
    streak: [u8; 3],
    calm: u8,
    missing: u8,
}

#[derive(PartialEq, Debug)]
pub enum Change {
    Start(Cause),
    End,
    Lost,
}

impl Detector {
    // Three sustained readings from the same source. A burst on a different
    // resource cannot complete a streak. The recovery threshold is lower.
    pub fn observe(&mut self, s: Sample) -> Option<Change> {
        let hot = [
            (Cause::Ram, s.free_mib.is_some_and(|x| x <= 2048)),
            (Cause::Disk, s.disk.is_some_and(Disk::stalled)),
            (Cause::Cpu, s.cpu.is_some_and(|x| x >= 95)),
        ];
        for (n, (_, hit)) in self.streak.iter_mut().zip(hot) {
            *n = if hit { n.saturating_add(1) } else { 0 };
        }
        if let Some(cause) = self.active {
            let absent = match cause {
                Cause::Cpu => s.cpu.is_none(),
                Cause::Ram => s.free_mib.is_none(),
                Cause::Disk => s.disk.is_none(),
            };
            let calm = s.cpu.is_none_or(|x| x < 85)
                && s.free_mib.is_none_or(|x| x >= 3072)
                && s.disk.is_none_or(Disk::calm);
            self.missing = if absent && !hot.iter().any(|(_, v)| *v) {
                self.missing + 1
            } else {
                0
            };
            self.calm = if !absent && calm { self.calm + 1 } else { 0 };
            let change = if self.calm >= 5 {
                Change::End
            } else if self.missing >= 10 {
                // Do not hold a permanent cap on the strength of a dead sensor.
                Change::Lost
            } else {
                return None;
            };
            *self = Self::default();
            return Some(change);
        }
        for (n, (cause, _)) in self.streak.iter().zip(hot) {
            if *n >= 3 {
                self.active = Some(cause);
                return Some(Change::Start(cause));
            }
        }
        None
    }
}
