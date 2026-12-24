use super::*;
use crate::docker::{Choice, Container, Manager, Mode};
use std::{os::windows::fs::OpenOptionsExt, path::PathBuf};

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "shift-docker-journal-test-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join(FILE));
        fs::remove_dir(&self.0).unwrap();
    }
}

#[test]
fn invalid_journal_blocks_recovery_until_repaired() {
    let dir = Folder::new();
    let mut manager = Manager::new(&dir.0, false);
    fs::write(dir.0.join(FILE), b"{").unwrap();
    assert!(manager.work().is_err());
    assert!(!manager.recovered());
    fs::remove_file(dir.0.join(FILE)).unwrap();
    assert!(manager.recovered());
}

fn fixture(n: usize) -> Entry {
    let original = Container {
        id: format!("{n:064x}"),
        name: format!("api-{n}"),
        started: "2026-12-16T09:08:31.000000000Z".into(),
        running: true,
        paused: false,
        nano: 1_000_000_000,
        quota: 0,
        period: 0,
    };
    Entry {
        choice: Choice {
            id: original.id.clone(),
            started: original.started.clone(),
            mode: Mode::Pause,
            milli: 0,
        },
        original,
    }
}

#[test]
fn full_plan_replaced_by_remaining_entries_then_cleared() {
    let dir = Folder::new();
    let mut plan: Vec<_> = (1..=64).map(fixture).collect();
    plan[0].choice.mode = Mode::Cpu;
    plan[0].choice.milli = 500;
    assert!(load(&dir.0).unwrap().is_empty());
    save(&dir.0, &plan).unwrap();
    assert_eq!(load(&dir.0).unwrap(), plan);
    save(&dir.0, &plan[..1]).unwrap();
    assert_eq!(load(&dir.0).unwrap(), plan[..1]);
    save(&dir.0, &[]).unwrap();
    save(&dir.0, &[]).unwrap();
    assert!(!dir.0.join(FILE).exists());
}

#[test]
fn invalid_replacements_keep_the_original() {
    let dir = Folder::new();
    let first = fixture(1);
    save(&dir.0, std::slice::from_ref(&first)).unwrap();
    let mut invalid = fixture(2);
    invalid.choice.id = first.choice.id.clone();
    assert!(save(&dir.0, &[invalid]).is_err());
    assert!(save(&dir.0, &[fixture(2), fixture(2)]).is_err());
    let too_many: Vec<_> = (1..=65).map(fixture).collect();
    assert!(save(&dir.0, &too_many).is_err());
    assert_eq!(load(&dir.0).unwrap(), [first]);
}

#[test]
fn blocked_publish_preserves_last_plan_and_removes_temporary_file() {
    let dir = Folder::new();
    save(&dir.0, &[fixture(1)]).unwrap();
    let lock = File::options()
        .read(true)
        .share_mode(0)
        .open(dir.0.join(FILE))
        .unwrap();
    assert!(save(&dir.0, &[fixture(2)]).is_err());
    drop(lock);
    assert_eq!(load(&dir.0).unwrap(), [fixture(1)]);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
}

#[test]
fn invalid_data_never_yields_a_partial_plan() {
    let dir = Folder::new();
    let file = dir.0.join(FILE);
    for entries in [
        vec![],
        vec![fixture(1), fixture(1)],
        (1..=65).map(fixture).collect(),
    ] {
        fs::write(
            &file,
            serde_json::to_vec(&Journal {
                version: VERSION,
                entries,
            })
            .unwrap(),
        )
        .unwrap();
        assert!(load(&dir.0).is_err());
    }
    let mut doc = serde_json::json!({"version":2,"entries":[fixture(1)]});
    fs::write(&file, doc.to_string()).unwrap();
    assert!(load(&dir.0).is_err());
    doc["version"] = 1.into();
    doc["unknown"] = true.into();
    fs::write(&file, doc.to_string()).unwrap();
    assert!(load(&dir.0).is_err());
    fs::write(&file, b"{").unwrap();
    assert!(load(&dir.0).is_err());
    fs::write(&file, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
    assert!(load(&dir.0).is_err());
}
