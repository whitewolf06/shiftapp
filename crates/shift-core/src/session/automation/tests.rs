use super::*;

fn auto() -> Auto {
    let mut a = Auto::default();
    a.status.rules.enabled = true;
    a
}
#[test]
fn two_games_or_focus_changes_do_not_undo_game() {
    let mut a = auto();
    assert!(matches!(a.decide(Some(true), false), Some(Action::Game)));
    assert!(a.decide(Some(true), true).is_none());
    assert!(a.decide(None, true).is_none());
    assert!(a.decide(Some(false), true).is_none());
    assert!(a.decide(Some(true), true).is_none());
    assert!(a.decide(Some(false), true).is_none());
    assert!(matches!(a.decide(Some(false), true), Some(Action::Work)));
    assert!(a.decide(Some(false), false).is_none());
}
#[test]
fn manual_choice_wins_and_resume_is_explicit() {
    let mut a = auto();
    a.decide(Some(true), false);
    a.manual(true);
    assert!(a.decide(Some(true), false).is_none());
    a.resume();
    assert!(matches!(a.decide(Some(true), false), Some(Action::Game)));
    a.manual(false);
    for _ in 0..4 {
        assert!(a.decide(Some(false), true).is_none());
    }
    a.manual(true);
    a.decide(Some(false), false);
    a.decide(Some(false), false);
    assert!(matches!(a.decide(Some(true), false), Some(Action::Game)));
}
#[test]
fn validate_rules_and_keep_old_settings_after_bad_edit() {
    let dir = std::env::temp_dir().join(format!("shift-auto-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut a = Auto::open(&dir, true);
    assert!(!a.status.rules.enabled && !a.status.startup);
    let exe = std::env::current_exe().unwrap();
    a.configure(
        &dir,
        Rules {
            enabled: true,
            paths: vec![exe.clone()],
        },
    )
    .unwrap();
    for paths in [
        vec![exe.clone(), exe.clone()],
        vec![],
        vec![PathBuf::from("game.exe")],
        vec![dir.clone()],
    ] {
        assert!(
            a.configure(
                &dir,
                Rules {
                    enabled: true,
                    paths
                }
            )
            .is_err()
        );
    }
    let b = Auto::open(&dir, true);
    assert!(b.status.rules.enabled);
    assert_eq!(b.status.rules.paths, [exe]);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn manual_override_blocks_reentry_and_auto_exit_restores_a_fixture() {
    use crate::{config::Config, projects::Selection};
    use std::process::{Command, Stdio};
    let dir = std::env::temp_dir().join(format!("shift-auto-live-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join(".git"), "").unwrap();
    let mut child = Command::new("node.exe")
        .current_dir(&dir)
        .args(["-e", "process.stdin.resume()"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let cfg = Config {
        dir: dir.clone(),
        test: true,
        test_shift: true,
        inventory: None,
        project: None,
        pid: None,
    };
    let (mut s, _) = Session::open(&cfg);
    let mut selection = Selection::from_path(&dir, None).unwrap();
    selection.roots.clear();
    assert_eq!(selection.members[0].0, child.id());
    assert!(s.apply(Action::Choose(selection)).error.is_none());
    let rules = Rules {
        enabled: true,
        paths: vec![std::env::current_exe().unwrap()],
    };
    assert!(s.apply(Action::Configure(rules)).error.is_none());
    let game = s.observe().unwrap();
    assert!(game.active && game.automation.owned);
    assert_eq!(game.pending_count, 1);
    assert!(s.apply(Action::Work).automation.held);
    assert!(s.observe().is_none());
    assert!(!s.active());
    s.apply(Action::Resume);
    assert!(s.observe().unwrap().active);
    // Simulate closing the game by matching a path with no running process.
    s.auto.status.rules.paths = vec![dir.join("never-running-test.exe")];
    s.auto.due = None;
    assert!(s.observe().is_none());
    s.auto.due = None;
    let work = s.observe().unwrap();
    assert!(!work.active && work.error.is_none());
    assert_eq!(work.pending_count, 0);
    drop(s);
    drop(child.stdin.take());
    child.wait().unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}
