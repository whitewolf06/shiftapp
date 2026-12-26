use super::{
    LagFeedback,
    pressure::{Cause, Sample},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs,
    io::{self, Read},
    path::Path,
    sync::mpsc::Receiver,
};

pub const KEEP: usize = 32;
pub type Events = VecDeque<Incident>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    #[default]
    Watch,
    Pending,
    Skipped,
    Gentle,
    Limited,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Point {
    pub at_ms: u64,
    pub sample: Sample,
}

// No paths, command lines, tokens, process names or chat text in this journal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Incident {
    #[serde(default)]
    pub stage: Stage,
    #[serde(default)]
    pub signals: [bool; 4],
    #[serde(default)]
    pub trace: Vec<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<LagFeedback>,
    pub at_ms: u64,
    pub game: bool,
    pub cause: Cause,
    pub sample: Sample,
    pub limited: usize,
    pub failed: usize,
    pub end_ms: Option<u64>,
    pub outcome: Outcome,
}

impl Incident {
    pub fn summary(&self) -> serde_json::Value {
        // Never copy the entire flight record to every MCP or panel poll.
        let mut value = serde_json::json!({"at_ms": self.at_ms, "game":self.game,"cause":self.cause,
            "sample":self.sample,"limited":self.limited,"failed":self.failed,
            "end_ms":self.end_ms,"outcome":self.outcome,"stage":self.stage,
            "signals":self.signals,"points":self.trace.len()});
        if let Some(feedback) = self.feedback {
            value["feedback"] = serde_json::json!(feedback);
        }
        value
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Active,
    Reported,
    Recovered,
    Interrupted,
    SensorLost,
    Released,
    Escalated,
}

pub fn read(dir: &Path) -> io::Result<Events> {
    let file = match fs::File::open(dir.join("guard-v2.json")).or_else(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            fs::File::open(dir.join("guard-v1.json"))
        } else {
            Err(e)
        }
    }) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Events::new()),
        other => other?,
    };
    if file.metadata()?.len() > 512 * 1024 {
        return Err(io::Error::other("Слишком большой журнал защиты."));
    }
    let mut rows: Events = serde_json::from_reader(file.take(512 * 1024))?;
    rows.truncate(KEEP);
    for row in &mut rows {
        row.trace.truncate(13);
        // Legacy incidents predate the stage field. A recorded cap in v1
        // always meant the strict (5%) step.
        if row.stage == Stage::Watch && row.limited > 0 {
            row.stage = Stage::Limited;
        }
        if row.outcome == Outcome::Active {
            row.outcome = Outcome::Interrupted;
        }
    }
    Ok(rows)
}

pub fn write(dir: &Path, rows: &Events) -> io::Result<()> {
    let tmp = dir.join("guard-v2.tmp");
    let data = serde_json::to_vec(rows)?;
    fs::write(&tmp, data)?;
    fs::rename(tmp, dir.join("guard-v2.json"))
}

// The sample loop never waits for storage. During slow I/O only the most
// recent snapshot is needed, including all intervening incidents.
pub fn writer(dir: &Path, rx: Receiver<()>, dashboard: crate::agent_hub::Dashboard) {
    while rx.recv().is_ok() {
        let rows = dashboard.guard_events();
        dashboard.guard_io(write(dir, &rows).is_err());
    }
}
