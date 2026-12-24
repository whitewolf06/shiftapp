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
fn timer_shared_between_mcp_and_tray_survives_disconnect() {
    let mut hub = Hub::default();
    let dir = dir();
    let change = |change| Packet {
        command: Command::Awake { change },
        ..sample()
    };
    let start = change(AwakeAction::Start { minutes: 180 });
    assert!(channel::call(&dir, &start).is_err());
    hub.configure(
        &dir,
        Settings {
            enabled: true,
            log: Level::Off,
        },
    )
    .unwrap();
    let reply = channel::call(&dir, &start).unwrap();
    assert_eq!(reply["awake"]["active"], true);
    hub.restrict(true);
    let more = hub
        .view
        .change_awake(&AwakeAction::Extend { minutes: 60 })
        .unwrap();
    assert!(more.remaining_seconds.unwrap().abs_diff(14400) < 3);
    let status = Packet {
        command: Command::Status,
        ..sample()
    };
    assert_eq!(
        channel::call(&dir, &status).unwrap()["awake"]["active"],
        true
    );
    hub.configure(&dir, Settings::default()).unwrap();
    assert!(hub.view.awake().active);
    hub.view.change_awake(&AwakeAction::Stop {}).unwrap();
    assert!(!hub.view.awake().active);
    drop(hub);
    fs::remove_dir_all(dir).unwrap();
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
fn pressure_is_reported_on_admission_release_and_after_recovery() {
    let dashboard = Dashboard::default();
    dashboard.lock().settings.enabled = true;
    let mut worker = Worker {
        dashboard: dashboard.clone(),
        dir: dir(),
        cache: Some((
            Instant::now(),
            Load {
                cpu_percent: 20,
                free_mib: 8192,
                cores: 8,
            },
        )),
    };
    let initial = worker.process(sample());
    assert!(
        initial["runner"]
            .as_str()
            .unwrap()
            .ends_with("shift-mcp.exe")
    );
    let secret = initial["ticket"].as_str().unwrap();
    for t in 1..=4 {
        dashboard.guard_update(
            Sample {
                cpu: Some(99),
                ..Default::default()
            },
            t,
        );
    }
    assert!(dashboard.notice().unwrap().starts_with("CPU"));
    assert!(dashboard.notice().is_none());
    let blocked = worker.process(sample());
    assert_eq!(blocked["reason"], "overload");
    assert_eq!(blocked["guard"]["active"], "cpu");
    assert!(blocked["ticket"].is_null());
    let release = worker.process(Packet {
        command: Command::Release {
            job: "tests".into(),
        },
        ..sample()
    });
    assert_eq!(release["guard"]["incidents"][0]["sample"]["cpu"], 99);
    for t in 5..=9 {
        dashboard.guard_update(
            Sample {
                cpu: Some(20),
                ..Default::default()
            },
            t,
        );
    }
    let status = worker.process(Packet {
        command: Command::Status,
        ..sample()
    });
    assert_eq!(status["guard"]["incidents"][0]["outcome"], "recovered");
    assert!(status["guard"]["active"].is_null());
    assert!(!status.to_string().contains(secret));
    assert!(status.to_string().len() < 4096);
    assert!(!worker.dir.join("agents").exists());
    fs::remove_dir_all(worker.dir).unwrap();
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
