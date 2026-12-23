use super::pressure::{Cause, Sample};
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

// No paths, command lines, tokens, process names or chat text in this journal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Incident {
    pub at_ms: u64,
    pub game: bool,
    pub cause: Cause,
    pub sample: Sample,
    pub limited: usize,
    pub failed: usize,
    pub end_ms: Option<u64>,
    pub outcome: Outcome,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Active,
    Recovered,
    Interrupted,
    SensorLost,
}

pub fn read(dir: &Path) -> io::Result<Events> {
    let file = match fs::File::open(dir.join("guard-v1.json")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Events::new()),
        other => other?,
    };
    let mut rows: Events = serde_json::from_reader(file.take(64 * 1024))?;
    rows.truncate(KEEP);
    for row in &mut rows {
        if row.outcome == Outcome::Active {
            row.outcome = Outcome::Interrupted;
        }
    }
    Ok(rows)
}

pub fn write(dir: &Path, rows: &Events) -> io::Result<()> {
    let tmp = dir.join("guard-v1.tmp");
    let data = serde_json::to_vec(rows)?;
    fs::write(&tmp, data)?;
    fs::rename(tmp, dir.join("guard-v1.json"))
}

// The sample loop never waits for storage. During slow I/O only the most
// recent snapshot is needed, including all intervening incidents.
pub fn writer(dir: &Path, rx: Receiver<()>, dashboard: crate::agent_hub::Dashboard) {
    while rx.recv().is_ok() {
        let rows = dashboard.guard_events();
        dashboard.guard_io(write(dir, &rows).is_err());
    }
}
