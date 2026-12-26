//! Cooperative admission. Clients never submit commands, paths, environments or PIDs.
mod budget;
pub mod channel;
pub mod managed;
pub mod queue_signal;
pub use budget::{Budget, Load, WORK_CPU_MAX, WORK_CPU_MIN};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Check,
    Build,
    Test,
    DockerBuild,
    DockerStart,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub job: String,
    pub project: String,
    pub operation: Operation,
    pub workers: u32,
    pub ram_mib: u32,
    #[serde(default)]
    pub adjustable: bool,
}

pub fn label(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c))
        && s.chars().any(char::is_alphanumeric)
}

impl Job {
    fn valid(&self) -> bool {
        label(&self.job)
            && label(&self.project)
            && (1..=256).contains(&self.workers)
            && (1..=1_048_576).contains(&self.ram_mib)
            && (self.operation != Operation::Check || self.workers == 1 && self.ram_mib <= 1024)
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum AwakeAction {
    Start { minutes: u32 },
    Extend { minutes: u32 },
    Until { time: String },
    Indefinite {},
    Stop {},
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Status,
    Awake {
        change: AwakeAction,
    },
    Request {
        task: Job,
    },
    Bind {
        ticket: String,
    },
    Release {
        job: String,
    },
    // Keep the original wire names for local build runners already installed.
    #[serde(rename = "queue_build")]
    Enqueue {
        task: Job,
        pid: u32,
    },
    #[serde(rename = "claim_build")]
    Claim,
    #[serde(rename = "finish_build")]
    Finish {
        success: bool,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Packet {
    pub owner: String,
    pub agent: String,
    pub command: Command,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    #[default]
    Off,
    Brief,
    Detailed,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub enabled: bool,
    pub log: Level,
}
