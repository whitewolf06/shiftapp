use serde_json::{Value, json};
use shift_core::agents::{Command, Level, Load, Packet};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: u64 = 2 * 1024 * 1024;
pub(super) fn record(
    dir: &Path,
    level: Level,
    p: &Packet,
    reply: &Value,
    load: Option<Load>,
) -> io::Result<()> {
    if level == Level::Off
        || !matches!(p.command, Command::Request { .. } | Command::Release { .. })
    {
        return Ok(());
    }
    let mut entry = json!({"time_ms":SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis(),
        "agent":p.agent,"mode":reply["mode"],"job":reply["job"]});
    if let Command::Request { task } = &p.command {
        entry["project"] = json!(task.project);
        entry["operation"] = json!(task.operation);
        entry["decision"] = reply["decision"].clone();
        entry["workers"] = reply["workers"].clone();
        entry["reason"] = reply["reason"].clone();
        if level == Level::Detailed {
            entry["load"] = json!(load);
            entry["requested_mib"] = json!(task.ram_mib);
            entry["requested_workers"] = json!(task.workers);
            entry["reserved_mib"] = reply["reserved_mib"].clone();
            entry["reserved_workers"] = reply["reserved_workers"].clone();
        }
    } else {
        entry["released"] = reply["released"].clone();
    }
    let mut line = entry.to_string();
    line.push('\n');
    let logs = dir.join("agents");
    fs::create_dir_all(&logs)?;
    let current = logs.join("decisions.jsonl");
    let backup = logs.join("previous.jsonl");
    for path in [&current, &backup] {
        if let Ok(meta) = fs::symlink_metadata(path) {
            if !meta.is_file() {
                return Err(io::Error::other("Invalid log path"));
            }
            if meta
                .created()?
                .elapsed()
                .is_ok_and(|age| age.as_secs() >= 7 * 24 * 3600)
            {
                fs::remove_file(path)?;
            }
        }
    }
    if let Ok(meta) = fs::metadata(&current)
        && meta.len() + line.len() as u64 > LIMIT
    {
        fs::rename(&current, &backup)?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(current)?
        .write_all(line.as_bytes())
}
