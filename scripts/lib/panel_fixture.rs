#![windows_subsystem = "windows"]
mod panel_apps;
mod panel_guard;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    thread,
    time::Duration,
};

fn request(id: u64, command: Value) -> Value {
    let mut out = io::stdout().lock();
    writeln!(out, "{}", json!({"v":1, "id":id, "request":command})).unwrap();
    out.flush().unwrap();
    let mut line = String::new();
    assert!(io::stdin().read_line(&mut line).unwrap() > 0);
    let reply: Value = serde_json::from_str(&line).unwrap();
    assert!(reply["v"] == 1 && reply["id"] == id);
    reply
}

fn checkpoint(dir: &Path, step: &str) {
    fs::write(dir.join(step), b"ready").unwrap();
    for _ in 0..1500 {
        if dir.join(format!("{step}.ack")).exists() {
            return;
        }
        if dir.join("cancel").exists() {
            std::process::exit(1)
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("Missing acknowledgement");
}

fn main() {
    if env::var("SHIFTAPP_PANEL_TEST").as_deref() != Ok("1") {
        std::process::exit(1)
    }
    let dir = std::path::PathBuf::from(env::var_os("SHIFTAPP_PANEL_DIR").unwrap());
    let failed = dir.join("failed");
    std::panic::set_hook(Box::new(move |info| {
        let line = info.location().map_or(0, |p| p.line());
        let _ = fs::write(&failed, format!("IPC test failed at client line {line}"));
    }));
    let fixture: Value =
        serde_json::from_slice(&fs::read(dir.join("fixture.json")).unwrap()).unwrap();
    let id = json!({"pid":fixture["pid"], "creation":fixture["creation"]});
    let start = request(1, json!({"kind":"status"}));
    panel_apps::select(&dir);
    assert!(start["data"]["page"] == "projects" && start["data"]["members"] == json!([]));
    assert!(start["data"]["active"] == false && start["data"]["busy"] == false);
    assert_eq!(start["data"]["agents"]["enabled"], false);
    assert_eq!(start["data"]["agents"]["log"], "off");
    let guard = &start["data"]["agents"]["guard"];
    assert!(guard["sample"].is_object());
    assert!(guard["incidents"].is_array());
    assert!(guard["log_error"].is_boolean());
    panel_guard::check(&dir);
    let agents = |id, enabled, log: &str| {
        request(
            id,
            json!({"kind":"agents","settings":{"enabled":enabled,"log":log}}),
        )
    };
    let connected = agents(601, true, "brief");
    assert_eq!(connected["data"]["agents"]["enabled"], true);
    assert_eq!(connected["data"]["agents"]["log"], "brief");
    assert!(dir.join("agent-channel.json").is_file());
    assert!(
        start["data"]["version"]
            .as_str()
            .is_some_and(|v| !v.is_empty())
    );
    let inventory = request(2, json!({"kind":"projects"}));
    let root = dir.join("fixture");
    let row = inventory["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| {
            r["root"]
                .as_str()
                .is_some_and(|path| path.eq_ignore_ascii_case(root.to_str().unwrap()))
        })
        .unwrap();
    let members = row["members"].as_array().unwrap();
    assert!(members.len() == 1);
    let node = &members[0];
    assert!(
        node["pid"] == id["pid"] && node["creation"] == id["creation"] && node["eligible"] == true
    );
    assert!(
        node["name"]
            .as_str()
            .unwrap()
            .eq_ignore_ascii_case("node.exe")
    );
    assert!(node["ports"].as_array().unwrap().contains(&fixture["port"]));
    assert!(
        node["working_set"].as_u64().unwrap() > 0 && node["private_bytes"].as_u64().unwrap() > 0
    );
    let stale = json!({"pid":id["pid"], "creation":"1"});
    assert!(request(3, json!({"kind":"choose","members":[stale]}))["error"].is_string());
    assert!(
        request(
            22,
            json!({"kind":"choose","members":[id],"watch":["unknown"]})
        )["error"]
            .is_string()
    );
    let selection = request(
        4,
        json!({"kind":"choose","members":[id],"watch":[row["root"]]}),
    );
    assert_eq!(selection["data"]["watch"], json!([row["root"]]));
    assert_eq!(selection["data"]["automatic"], 0);
    assert!(selection["data"]["members"] == json!([id]) && selection["data"]["active"] == false);
    checkpoint(&dir, "selected");
    let diagnostic = request(10, json!({"kind":"status"}));
    assert_eq!(diagnostic["data"]["diagnostics"]["recording"], false);
    assert_eq!(diagnostic["data"]["diagnostics"]["auto"], false);
    assert_eq!(
        request(11, json!({"kind":"autoenable"}))["data"]["diagnostics"]["auto"],
        true
    );
    let game = request(5, json!({"kind":"game"}));
    panel_apps::applied(&dir, &game);
    assert_eq!(game["data"]["diagnostics"]["automatic"], true);
    assert!(game["data"]["game_since"].is_string());
    assert!(request(604, json!({"kind":"outside"}))["error"].is_string());
    assert_eq!(
        agents(602, true, "detailed")["data"]["agents"]["log"],
        "detailed"
    );
    assert!(agents(603, false, "off")["error"].is_string());
    assert!(dir.join("agent-channel.json").is_file());
    let mut sampled = false;
    for i in 0..100 {
        let state = request(100 + i, json!({"kind":"status"}));
        let d = &state["data"]["diagnostics"];
        assert!(d["error"].is_null(), "{d}");
        if d["latest"]["group_cpu_pct"].is_number() {
            // The project and the separately configured app both contribute to group CPU.
            assert_eq!(d["latest"]["group_alive"], 2);
            assert!(d["latest"]["outside"].is_string());
            assert!(d["latest"]["ram_available_mib"].is_number());
            // smoke-panel copies the core alone. Missing FPS must not block recording.
            assert_eq!(d["latest"]["frame_state"], "missing");
            assert!(d["latest"]["fps"].is_null() && d["fps_permission"].is_null());
            for key in [
                "disk_c_busy_pct",
                "disk_c_queue",
                "disk_c_read_ms",
                "disk_c_write_ms",
                "disk_c_age_ms",
            ] {
                assert!(d["latest"].get(key).is_some(), "missing {key}");
            }
            assert!(d["bytes"].as_u64().unwrap() > 0);
            sampled = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    assert!(sampled);
    assert_eq!(game["data"]["report"][0]["ok"], true);
    assert!(request(501, json!({"kind":"mark"}))["error"].is_null());
    let live = request(505, json!({"kind":"recent", "session":null, "after":0}));
    let now = &live["data"];
    assert!(now["session"].is_number() && now["has_docker"] == true);
    assert_eq!(now["has_disk"], true);
    assert_eq!(now["rows"][0]["frame_state"], "missing");
    assert_eq!(now["marks"].as_array().unwrap().len(), 1);
    assert!(
        now["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["outside"].is_string())
    );
    let offset = now["count"].as_u64().unwrap() - 1;
    let tail = request(
        506,
        json!({"kind":"recent","session":now["session"], "after":offset}),
    );
    assert_eq!(tail["data"]["start"], offset);
    assert_eq!(
        tail["data"]["rows"][0]["elapsed_ms"],
        now["rows"][offset as usize]["elapsed_ms"]
    );
    let history = request(
        502,
        json!({"kind":"history","file":null,"at":null,"wide":true}),
    );
    assert!(
        history["data"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "mark")
    );
    assert_eq!(history["data"]["has_docker"], true);
    assert_eq!(history["data"]["has_disk"], true);
    assert_eq!(history["data"]["rows"][0]["frame_state"], "missing");
    assert_eq!(history["data"]["marks"].as_array().unwrap().len(), 1);
    assert!(
        history["data"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["mark"] == "1" && r["game"] == "1")
    );
    assert!(request(503, json!({"kind":"startup","on":true}))["error"].is_string());
    assert!(game["data"]["active"] == true && game["data"]["pending_count"] == 1);
    assert!(request(6, json!({"kind":"choose","members":[]}))["error"].is_string());
    checkpoint(&dir, "game");
    let work = request(7, json!({"kind":"work"}));
    assert_eq!(work["data"]["apps"]["pending"], 0);
    assert_eq!(work["data"]["diagnostics"]["recording"], false);
    assert!(work["data"]["game_since"].is_null());
    assert!(request(605, json!({"kind":"outside"}))["error"].is_string());
    assert_eq!(work["data"]["report"][0]["ok"], true);
    assert_eq!(
        agents(604, false, "off")["data"]["agents"]["enabled"],
        false
    );
    assert!(!dir.join("agent-channel.json").exists());
    assert!(!dir.join("agents").exists());
    assert!(request(504, json!({"kind":"mark"}))["error"].is_string());
    assert_eq!(
        request(12, json!({"kind":"autodisable"}))["data"]["diagnostics"]["auto"],
        false
    );
    assert_eq!(
        request(13, json!({"kind":"record"}))["data"]["diagnostics"]["recording"],
        true
    );
    assert_eq!(
        request(14, json!({"kind":"stoprecord"}))["data"]["diagnostics"]["recording"],
        false
    );
    assert!(work["data"]["active"] == false && work["data"]["members"] == json!([id]));
    let clear = request(8, json!({"kind":"choose","members":[]}));
    assert!(clear["data"]["members"] == json!([]) && clear["data"]["pending_count"] == 0);
    assert!(request(15, json!({"kind":"containerstats"}))["error"].is_string());
    if fixture["docker_stats"] == true {
        let inventory = request(16, json!({"kind":"containers"}));
        let rows = inventory["data"].as_array().unwrap();
        checkpoint(&dir, "counters");
        let mut measured = false;
        for index in 0..4 {
            let start = std::time::Instant::now();
            let frame = request(17 + index, json!({"kind":"containerstats"}));
            let data = &frame["data"];
            assert!(data["processors"].as_u64().is_some_and(|n| n > 0));
            let items = data["items"].as_array().unwrap();
            assert!(items.len() == rows.len());
            for (item, row) in items.iter().zip(rows) {
                assert!(item["id"] == row["id"] && item["started"] == row["started"]);
                assert!(index > 0 || item["cpu"].is_null());
                measured |= item["cpu"].is_number() && item["ram"].is_number();
            }
            if index < 3 {
                thread::sleep(Duration::from_secs(2).saturating_sub(start.elapsed()));
            }
        }
        assert!(rows.is_empty() || measured);
        let state = request(21, json!({"kind":"status"}));
        assert_eq!(state["data"]["docker"], json!({"items":[], "pending":0}));
    }
    checkpoint(&dir, "navigate");
    let mut open = false;
    for i in 0..60 {
        let status = request(300 + i, json!({"kind":"status"}));
        if status["data"]["page"] == "servers" && status["data"]["navigation"] == 2 {
            open = true;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(open);
    let scan = request(23, json!({"kind":"servers"}));
    assert_eq!(scan["data"]["read_only"], true);
    assert!(
        scan["data"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["creation"].is_string())
    );
    assert!(
        request(
            24,
            json!({"kind":"confirmserver","scan":scan["data"]["scan"],
        "pid":id["pid"],"creation":id["creation"]})
        )["error"]
            .is_string()
    );
    panel_apps::automation(&dir);
    fs::write(dir.join("done"), b"ok").unwrap();
}
