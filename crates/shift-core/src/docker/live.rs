//! Explicit opt-in only. No container IDs can be provided by the caller.
use super::{Backend, Choice, Manager, Mode, api::Desktop, select};
use std::{
    fs,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

fn command(args: &[&str]) -> std::process::Command {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    let mut cmd = Command::new(r"C:\Program Files\Docker\Docker\resources\bin\docker.exe");
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("DOCKER_")
        {
            cmd.env_remove(key);
        }
    }
    cmd.args(["--host", "npipe:////./pipe/dockerDesktopLinuxEngine"])
        .args(args)
        .creation_flags(0x08000000)
        .stdin(Stdio::null());
    cmd
}

struct Fixtures(Vec<String>);
impl Fixtures {
    fn add(&mut self, limited: bool) {
        let mut cmd = command(&[
            "run",
            "--pull",
            "never",
            "--rm",
            "--detach",
            "--network",
            "none",
            "--read-only",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--label",
            "shiftapp.test=disposable",
            "--entrypoint",
            "/bin/sleep",
        ]);
        if limited {
            cmd.args(["--cpus", "1"]);
        }
        let result = cmd.args(["redis:7-alpine", "120"]).output().unwrap();
        assert!(
            result.status.success(),
            "Local redis:7-alpine test image required"
        );
        let id = String::from_utf8(result.stdout).unwrap().trim().to_owned();
        assert!(id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()));
        self.0.push(id);
    }
}
impl Drop for Fixtures {
    fn drop(&mut self) {
        // Only containers whose full IDs came from our own successful run.
        // The sleep timeout and --rm also cover an interrupted test process.
        for id in &self.0 {
            let _ = command(&["unpause", id]).output();
            let _ = command(&["stop", "--time", "1", id]).output();
        }
    }
}

#[test]
#[ignore = "creates and removes five disposable local Docker Desktop containers"]
fn docker_desktop_roundtrip() {
    let mut fixtures = Fixtures(vec![]);
    for limited in [false, true, false, true, false] {
        fixtures.add(limited);
    }
    let root = std::env::temp_dir().join(format!(
        "shift-docker-live-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let original = Desktop.inspect(&fixtures.0).unwrap();
    let mut manager = Manager::new(&root, false);
    for (name, pauses, recover) in [
        ("all paused", 5, false),
        ("1 CPU total", 0, true),
        ("mixed", 2, false),
    ] {
        let choices = original
            .iter()
            .enumerate()
            .map(|(i, c)| Choice {
                id: c.id.clone(),
                started: c.started.clone(),
                mode: if i < pauses { Mode::Pause } else { Mode::Cpu },
                milli: if i < pauses { 0 } else { 200 },
            })
            .collect::<Vec<_>>();
        let selection = select(&original, &choices).unwrap();
        manager.choose(selection.clone()).unwrap();
        let start = Instant::now();
        manager.game().unwrap();
        let enter = start.elapsed();
        let live = Desktop.inspect(&fixtures.0).unwrap();
        assert!(selection.iter().all(|e| live.iter().any(|c| e.applied(c))));
        assert_eq!(live.iter().filter(|c| c.paused).count(), pauses);
        assert_eq!(manager.status().pending, 5);
        let start = Instant::now();
        if recover {
            manager = Manager::new(&root, false);
        }
        manager.work().unwrap();
        println!(
            "{name}: Docker game {enter:?}, restore {:?}, after restart {recover}",
            start.elapsed()
        );
        assert!(!manager.active());
        let after = Desktop.inspect(&fixtures.0).unwrap();
        for old in &original {
            let c = after.iter().find(|a| a.id == old.id).unwrap();
            assert!(c.running && !c.paused && c.started == old.started && c.same_limits(old));
        }
    }
    fs::remove_dir(&root).unwrap();
    drop(fixtures);
}
