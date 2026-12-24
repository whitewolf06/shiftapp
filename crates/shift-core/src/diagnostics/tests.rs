use super::*;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[test]
fn isolated_preview_does_not_start_a_recording() {
    let folder = Folder::new();
    let diag = Diagnostics::new(&folder.0);
    let game = State {
        active: true,
        game_since: Some("2026-12-15T00:00:00.000".into()),
        ..Default::default()
    };
    let (tx, rx) = mpsc::channel();
    preview(&game, true, move |value| tx.send(value).unwrap());
    let value = rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    assert_eq!(value["game_since"], game.game_since.unwrap());
    assert!(value["outside"].is_string());
    assert_eq!(value["outside_docker"], "unavailable");
    assert!(!diag.status().recording);
    assert_eq!(diag.status().samples, 0);
    assert_eq!(diag.status().usage.bytes, 0);
}

struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "shift-diag-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn wait(diag: &Diagnostics, condition: impl Fn(&Status) -> bool) {
    let t = Instant::now();
    while !condition(&diag.status()) {
        assert!(
            t.elapsed() < Duration::from_secs(15),
            "timeout {:?}",
            diag.status().error
        );
        thread::sleep(Duration::from_millis(30));
    }
}

#[test]
fn disk_flows_from_guard_to_status_live_tail_and_archived_incidents() {
    let folder = Folder::new();
    let work = State::default();
    let d = Diagnostics::new(&folder.0);
    let disk = crate::guard::Disk {
        busy: 97,
        queue: 2.5,
        read_ms: Some(125.5),
        write_ms: None,
    };
    work.agents.guard_update(
        crate::guard::Sample {
            disk: Some(disk),
            ..Default::default()
        },
        0,
    );
    d.start(&work, false);
    wait(&d, |s| s.samples >= 1);
    let latest = serde_json::to_value(d.status().latest).unwrap();
    assert_eq!(latest["disk_c_busy_pct"], 97);
    assert!(latest["disk_c_age_ms"].is_number());
    let (send, rx) = mpsc::channel();
    d.recent(None, 0, move |value| send.send(value).unwrap());
    let live = rx.recv_timeout(Duration::from_secs(3)).unwrap().unwrap();
    d.stop();
    drop(d);
    let archive = history::read(&folder.0.join("diagnostics"), None, None, true).unwrap();
    for data in [live, archive] {
        assert_eq!(data["has_disk"], true);
        let row = &data["rows"][0];
        assert_eq!(row["disk_c_busy_pct"], "97");
        assert_eq!(row["disk_c_queue"], "2.5");
        assert_eq!(row["disk_c_read_ms"], "125.5");
        assert!(row.get("disk_c_write_ms").is_none());
        assert!(row["disk_c_age_ms"].is_string());
        let events = data["events"].as_array().unwrap();
        assert!(
            events
                .iter()
                .any(|e| e["kind"] == "disk" && e["value"] == 97.0)
        );
        assert!(
            events
                .iter()
                .any(|e| e["kind"] == "disk_latency" && e["value"] == 125.5)
        );
    }
}

#[test]
fn manual_spans_modes_auto_only_on_successful_edges_and_never_restarts_after_stop() {
    let folder = Folder::new();
    let work = State::default();
    let game = State {
        active: true,
        ..State::default()
    };
    {
        let d = Diagnostics::new(&folder.0);
        d.profile(&work, &game);
        assert!(!d.status().recording);
        assert!(!d.path.exists());
        d.set_auto(true).unwrap();
        d.start(&work, false);
        d.profile(&work, &game);
        d.profile(&game, &work);
        assert!(d.status().recording && !d.status().automatic);
        wait(&d, |s| s.samples >= 2);
        let status = d.status();
        assert!(status.latest.is_some() && status.usage.bytes > 0);
        let (send, rx) = mpsc::channel();
        d.recent(None, 0, move |value| send.send(value).unwrap());
        let live = rx.recv_timeout(Duration::from_secs(3)).unwrap().unwrap();
        assert_eq!(live["session"], 1);
        assert!(live["rows"].as_array().unwrap().len() >= 2);
        d.stop();
    }
    let dir = folder.0.join("diagnostics");
    let path = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
    let data = fs::read_to_string(path).unwrap();
    assert!(data.lines().count() >= 3);
    assert!(data.contains("wsl_cpu_pct"));
    let d = Diagnostics::new(&folder.0);
    assert!(d.status().auto);
    d.profile(
        &work,
        &State {
            active: true,
            error: Some("test".into()),
            ..Default::default()
        },
    );
    assert!(!d.status().recording);
    d.profile(&work, &game);
    assert!(d.status().automatic);
    d.stop();
    d.profile(&game, &game);
    assert!(!d.status().recording);
    d.profile(&game, &work);
    d.profile(&work, &game);
    assert!(d.status().automatic);
    d.profile(&game, &work);
    assert!(!d.status().recording);
    d.set_auto(false).unwrap();
    drop(d);
    assert!(!Diagnostics::new(&folder.0).status().auto);
}

#[test]
fn failed_session_reports_error_and_allows_retry() {
    let folder = Folder::new();
    let dir = folder.0.join("diagnostics");
    fs::write(&dir, "reserved").unwrap();
    let d = Diagnostics::new(&folder.0);
    d.start(&State::default(), false);
    wait(&d, |s| s.error.is_some() && !s.recording);
    assert_eq!(fs::read_to_string(&dir).unwrap(), "reserved");
    fs::remove_file(dir).unwrap();
    d.start(&State::default(), false);
    wait(&d, |s| s.samples > 0);
    assert!(d.status().error.is_none());
}
#[test]
fn mark_requires_consent_and_survives_immediate_stop() {
    let folder = Folder::new();
    let d = Diagnostics::new(&folder.0);
    assert!(d.mark().is_err());
    d.start(&State::default(), false);
    d.mark().unwrap();
    d.stop();
    let (send, rx) = mpsc::channel();
    d.history(None, None, true, move |v| send.send(v).unwrap());
    let result = rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    assert_eq!(result["marks"].as_array().unwrap().len(), 1);
    assert_eq!(result["events"][0]["kind"], "mark");
    assert_eq!(result["file"].as_str().unwrap().len(), 20);
}
