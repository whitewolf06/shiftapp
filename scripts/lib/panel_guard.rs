//! Only the isolated tray receives a posted test key. No physical input.
use super::{checkpoint, request};
use serde_json::{Value, json};
use std::path::Path;

pub fn check(dir: &Path) {
    let save = |id, mode: &str, key| {
        request(
            id,
            json!({"kind":"protection","settings":{
                "mode":mode, "telemetry":true,"hotkey":key
            }}),
        )
    };
    let disabled = save(801, "off", false);
    assert_eq!(disabled["data"]["agents"]["guard"]["key_registered"], false);
    assert!(dir.join("protection-v1.json").is_file());
    let manual = request(802, json!({"kind":"relieve"}));
    let current = &manual["data"]["agents"]["guard"];
    assert_eq!(current["active"], "manual");
    assert_eq!(current["stage"], "limited");
    let at = &current["incidents"][0]["at_ms"];
    let trace = request(803, json!({"kind":"trace","at_ms":at}));
    assert!(
        trace["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["at_ms"] == *at)
    );
    let release = |id, stamp: &Value| request(id, json!({"kind":"releaseload","at_ms":stamp}));
    assert!(release(804, at)["data"]["agents"]["guard"]["active"].is_null());
    let enabled = save(805, "ask", true);
    assert_eq!(enabled["data"]["agents"]["guard"]["key_registered"], true);
    checkpoint(dir, "relief");
    let after = request(806, json!({"kind":"status"}));
    let current = &after["data"]["agents"]["guard"];
    assert_eq!(current["active"], "manual");
    let second = &current["incidents"][0]["at_ms"];
    assert_ne!(second, at);
    assert!(release(807, at)["error"].is_string());
    assert_eq!(
        release(808, second)["data"]["agents"]["guard"]["incidents"][0]["outcome"],
        "released"
    );
    assert_eq!(
        save(809, "auto", true)["data"]["agents"]["guard"]["settings"]["mode"],
        "auto"
    );
}
