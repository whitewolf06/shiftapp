use super::*;

#[path = "group_tests.rs"]
mod group;
use std::fs;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, NORMAL_PRIORITY_CLASS};

#[test]
fn restricts_lowering_and_restoration() {
    use Priority::*;
    assert!(Normal.can_lower() && AboveNormal.can_lower());
    assert!(!BelowNormal.can_lower() && !Other.can_lower());

    let target = Target {
        pid: 101,
        creation: 8,
    };
    let reused = Target {
        creation: 9,
        ..target
    };
    for original in [Normal, AboveNormal] {
        let mut entry = Journal::prepare(target, original);
        assert_eq!(
            plan_restore(entry, Some((target, original))),
            Restore::Unchanged
        );
        for phase in [Phase::Prepared, Phase::Applied] {
            entry.phase = phase;
            assert_eq!(
                plan_restore(entry, Some((target, BelowNormal))),
                Restore::Set(original)
            );
            assert_eq!(plan_restore(entry, None), Restore::Stale);
            assert_eq!(
                plan_restore(entry, Some((reused, BelowNormal))),
                Restore::Stale
            );
            assert_eq!(
                plan_restore(entry, Some((target, Other))),
                Restore::ExternalChange
            );
        }
    }
}

// Spawn a second copy of the test binary. It only waits for the parent's pipe to close.
#[test]
#[ignore = "служебный процесс для тестов приоритета"]
fn wait_for_parent() {
    if std::env::var_os("SHIFTAPP_TEST_PIPE").is_some() {
        let _ = std::io::stdin().read(&mut [0]);
    }
}

struct Fixture {
    child: Child,
    dir: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "profile::tests::wait_for_parent"])
            .env("SHIFTAPP_TEST_PIPE", "1")
            .creation_flags(CREATE_NO_WINDOW.0 | NORMAL_PRIORITY_CLASS.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let dir =
            std::env::temp_dir().join(format!("shift-core-{}-{}", std::process::id(), child.id()));
        fs::create_dir(&dir).unwrap();
        Self { child, dir }
    }

    fn engine(&self) -> Engine {
        Engine::new(self.dir.clone())
    }

    fn process(&self) -> Process {
        Process::open(self.child.id(), true).unwrap().unwrap()
    }

    fn stop(&mut self) {
        drop(self.child.stdin.take());
        self.child.wait().unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop();
        let _ = journal::remove(&self.dir);
        let _ = fs::remove_dir(&self.dir);
    }
}

#[test]
fn only_the_selected_process_changes_and_recovery_is_repeatable() {
    let fixture = Fixture::new();
    let other = Fixture::new();
    let mut engine = fixture.engine();
    let process = fixture.process();
    let target = process.target;
    let pid = target.pid;

    assert!(engine.select(std::process::id()).is_err());
    assert!(engine.select_checked(pid, target.creation + 1).is_err());
    assert_eq!(engine.target(), None);
    engine.select_checked(pid, target.creation).unwrap();
    assert_eq!(process.priority().unwrap(), Priority::Normal);
    assert!(!engine.active());

    for original in [Priority::Normal, Priority::AboveNormal] {
        process.set_and_verify(original).unwrap();
        engine.game().unwrap();
        engine.game().unwrap();
        assert!(engine.active());
        assert!(engine.select(other.child.id()).is_err());
        assert_eq!(process.priority().unwrap(), Priority::BelowNormal);
        assert_eq!(other.process().priority().unwrap(), Priority::Normal);
        engine.work().unwrap();
        engine.work().unwrap();
        assert_eq!(process.priority().unwrap(), original);
        assert!(!engine.active());
    }

    engine.game().unwrap();
    drop(engine);
    assert_eq!(process.priority().unwrap(), Priority::BelowNormal);
    let mut restarted = fixture.engine();
    restarted.recover().unwrap();
    restarted.recover().unwrap();
    assert_eq!(process.priority().unwrap(), Priority::AboveNormal);
}

#[test]
fn recovery_handles_both_sides_of_the_write_ahead_record() {
    let fixture = Fixture::new();
    let process = fixture.process();
    let entry = Journal::prepare(process.target, Priority::Normal);
    for changed in [false, true] {
        journal::save(&fixture.dir, &[entry], false).unwrap();
        assert!(journal::save(&fixture.dir, &[entry], false).is_err());
        if changed {
            process.set_and_verify(Priority::BelowNormal).unwrap();
        }
        let mut engine = fixture.engine();
        assert!(engine.select(process.target.pid).is_err());
        engine.recover().unwrap();
        assert_eq!(process.priority().unwrap(), Priority::Normal);
        assert!(journal::load(&fixture.dir).unwrap().is_empty());
    }
}

#[test]
fn skips_external_changes_and_dead_targets_once() {
    let mut fixture = Fixture::new();
    let mut engine = fixture.engine();
    let process = fixture.process();
    engine.select(process.target.pid).unwrap();
    engine.game().unwrap();
    process.set_and_verify(Priority::AboveNormal).unwrap();
    assert!(engine.work().is_err());
    assert_eq!(process.priority().unwrap(), Priority::AboveNormal);
    assert!(!engine.active());
    engine.work().unwrap();
    engine.game().unwrap();
    fixture.stop();
    assert!(engine.work().is_err());
    assert!(!engine.active());
    assert_eq!(engine.target(), None);
    assert!(journal::load(&fixture.dir).unwrap().is_empty());
}

#[test]
fn malformed_journal_blocks_changes_without_overwriting_the_file() {
    let fixture = Fixture::new();
    let process = fixture.process();
    let mut engine = fixture.engine();
    engine.select(process.target.pid).unwrap();
    let path = fixture.dir.join("recovery.json");
    fs::write(&path, b"{").unwrap();
    assert!(engine.require_work().is_err());
    assert!(engine.game().is_err());
    assert!(engine.recover().is_err());
    assert_eq!(fs::read(path).unwrap(), b"{");
    assert_eq!(process.priority().unwrap(), Priority::Normal);
}

#[test]
fn locked_mark_keeps_prepared_journal_and_allows_recovery() {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;

    let fixture = Fixture::new();
    let process = fixture.process();
    let mut engine = fixture.engine();
    engine.select(process.target.pid).unwrap();

    // Reproduce an interruption just after setting the priority, before replacing the record.
    let entry = Journal::prepare(process.target, Priority::Normal);
    journal::save(&fixture.dir, &[entry], false).unwrap();
    engine.pending = vec![entry];
    process.set_and_verify(Priority::BelowNormal).unwrap();
    let lock = fs::File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(fixture.dir.join("recovery.json"))
        .unwrap();
    assert!(engine.game().is_err());
    assert!(engine.active());
    assert_eq!(journal::load(&fixture.dir).unwrap(), vec![entry]);

    // Restoration succeeds but the temporary sharing violation also prevents deletion.
    let mut restarted = fixture.engine();
    assert!(restarted.recover().is_err());
    assert!(restarted.active());
    assert_eq!(process.priority().unwrap(), Priority::Normal);
    assert_eq!(journal::load(&fixture.dir).unwrap(), vec![entry]);
    drop(lock);
    restarted.recover().unwrap();
    assert!(!restarted.active());
    assert!(journal::load(&fixture.dir).unwrap().is_empty());
}
