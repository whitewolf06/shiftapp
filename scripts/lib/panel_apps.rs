//! Use the actual panel protocol and a private copy of the game executable.
use super::{checkpoint, request};
use serde_json::{Value, json};
use std::{path::Path, thread, time::Duration};

pub fn select(dir: &Path) {
    let inventory = request(700, json!({"kind":"applist"}));
    let rows = inventory["data"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    let path = dir.join("shiftapp-fixture.exe");
    assert_eq!(rows[0]["path"], json!(path));
    assert_eq!(rows[0]["count"], 1);
    let rules = json!([{"path":path,"mode":"low"}]);
    let reply = request(701, json!({"kind":"applications","rules":rules}));
    assert_eq!(reply["data"]["apps"]["rules"], rules);
    assert_eq!(reply["data"]["apps"]["pending"], 0);
}

pub fn applied(dir: &Path, game: &Value) {
    let path = dir.join("shiftapp-fixture.exe");
    assert_eq!(game["data"]["apps"]["applied"][path.to_str().unwrap()], 1);
    let clear = request(702, json!({"kind":"applications","rules":[]}));
    assert!(clear["error"].is_string());
}

fn wait_for_mode(active: bool, base: u64) {
    for i in 0..80 {
        let reply = request(base + i, json!({"kind":"status"}));
        let state = &reply["data"];
        if state["active"] == active && state["busy"] == false {
            assert_eq!(state["automation"]["owned"], active);
            assert_eq!(state["apps"]["pending"], u64::from(active));
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
    panic!("Automatic mode change did not arrive");
}

pub fn automation(dir: &Path) {
    // The project has been cleared and the agent channel disabled. Only the app rule is left.
    let rules = json!({"enabled":true,"paths":[dir.join("shiftapp-game.exe")]});
    let reply = request(703, json!({"kind":"configure","rules":rules}));
    assert_eq!(reply["data"]["automation"]["enabled"], true);
    checkpoint(dir, "start-game");
    wait_for_mode(true, 800);
    checkpoint(dir, "stop-game");
    wait_for_mode(false, 900);
    let clear = request(704, json!({"kind":"applications","rules":[]}));
    assert_eq!(clear["data"]["apps"]["rules"], json!([]));
}
