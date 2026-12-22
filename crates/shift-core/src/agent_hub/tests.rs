use super::*;
use crate::{
    config::Config,
    session::{Action, Session},
};
use shift_core::agents::{Job, Level, Operation, channel};
use std::fs;

fn dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!("shift-test-{}", channel::identifier().unwrap()));
    fs::create_dir(&path).unwrap();
    path
}

fn sample() -> Packet {
    Packet {
        agent: "tester".into(),
        owner: "hidden-session".into(),
        command: Command::Request {
            task: Job {
                project: "example".into(),
                job: "tests".into(),
                operation: Operation::Test,
                ram_mib: 1024,
                workers: 1,
                adjustable: false,
            },
        },
    }
}

#[test]
fn agent_only_game_session_survives_panel_closure_and_preferences_survive_restart() {
    let dir = dir();
    let cfg = Config {
        dir: dir.clone(),
        test: true,
        test_shift: true,
        inventory: None,
        project: None,
        pid: None,
    };
    let (mut core, state) = Session::open(&cfg);
    assert!(!state.has_targets());
    assert!(channel::call(&dir, &sample()).is_err());
    let enabled = Settings {
        enabled: true,
        log: Level::Off,
    };
    assert!(core.apply(Action::Agents(enabled)).has_targets());
    let game = core.apply(Action::Game);
    assert!(game.active);
    let r = channel::call(&dir, &sample()).unwrap();
    assert_eq!(r["reason"], "game");
    assert_eq!(game.agents.snapshot()["rows"][0]["decision"], "defer");
    assert!(
        core.apply(Action::Agents(Settings::default()))
            .error
            .is_some()
    );
    assert!(!dir.join("agents").exists());
    assert!(!core.apply(Action::Toggle).active);
    let status = Packet {
        command: Command::Status,
        ..sample()
    };
    assert_eq!(channel::call(&dir, &status).unwrap()["mode"], "work");
    drop(core);
    assert!(channel::call(&dir, &sample()).is_err());
    let (mut core, after) = Session::open(&cfg);
    assert!(after.agents.enabled());
    assert_eq!(after.agents.snapshot()["rows"], json!([]));
    assert!(
        !core
            .apply(Action::Agents(Settings::default()))
            .has_targets()
    );
    assert!(channel::call(&dir, &sample()).is_err());
    drop(core);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn journal_is_opt_in_bounded_and_does_not_capture_owner() {
    let dir = dir();
    let file = dir.join("agents/decisions.jsonl");
    let reply = json!({"decision":"defer","reason":"game","mode":"game","job":"tests","workers":0});
    let write = |level| {
        journal::record(
            &dir,
            level,
            &sample(),
            &reply,
            Some(Load {
                cpu_percent: 16,
                free_mib: 18123,
                cores: 8,
            }),
        )
        .unwrap()
    };
    write(Level::Off);
    assert!(!file.exists());
    write(Level::Brief);
    let line = fs::read_to_string(&file).unwrap();
    assert!(!line.contains("hidden-session"));
    assert!(!line.contains("free_mib"));
    assert!(line.contains("defer"));
    for _ in 0..2 {
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_len(2 * 1024 * 1024)
            .unwrap();
        write(Level::Detailed);
        assert!(fs::read_to_string(&file).unwrap().contains("18123"));
        assert_eq!(fs::read_dir(dir.join("agents")).unwrap().count(), 2);
    }
    fs::remove_dir_all(dir).unwrap();
}
