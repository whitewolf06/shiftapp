use crate::skill;
use serde_json::{Value, json};
use shift_core::agents::{Command, Packet, channel, label};
use std::path::PathBuf;

const VERSION: &str = "2025-11-25";
const INSTRUCTIONS: &str = "Use shiftapp before heavy local work. Check for a user-wide shiftapp skill locally. Only if absent, use get_skill once and install SKILL.md with the client's permission. No polling. For an explicitly prioritized build use the local --queue-build runner once and skip request_resources for that build. See the bundled skill for arguments. Otherwise use one request_resources per bounded build/test/container start. On defer do not run. Respect worker limits. If issued a ticket, run the approved build/test locally once with the ShiftApp runner --run <ticket> -- <executable> <args>. Do not bypass a refused launch. Release on completion in the same session. Read/edit without calls.";

pub struct Session {
    owner: String,
    dir: PathBuf,
    agent: Option<String>,
    ready: bool,
}

type ResultValue = Result<Value, (i32, &'static str)>;
const INVALID: (i32, &str) = (-32602, "Invalid parameters");

impl Session {
    pub fn new(owner: String, dir: PathBuf) -> Self {
        Self {
            owner,
            dir,
            agent: None,
            ready: false,
        }
    }

    pub fn reply(&mut self, bytes: &[u8]) -> Option<Value> {
        let error = |id: Value, code: i32, message: &str| json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}});
        let Ok(request) = serde_json::from_slice::<Value>(bytes) else {
            return Some(error(Value::Null, -32700, "Parse error"));
        };
        if request["jsonrpc"] != "2.0" || !request["method"].is_string() {
            return Some(error(Value::Null, -32600, "Invalid request"));
        }
        let method = request["method"].as_str()?;
        if request.get("id").is_none() {
            if method == "notifications/initialized" && self.agent.is_some() {
                self.ready = true;
            }
            return None;
        }
        let id = request["id"].clone();
        if !(id.is_string() || id.is_i64() || id.is_u64()) {
            return Some(error(Value::Null, -32600, "Invalid request ID"));
        }
        match self.dispatch(method, &request["params"]) {
            Ok(value) => Some(json!({"jsonrpc":"2.0","id":id,"result":value})),
            Err((code, message)) => Some(error(id, code, message)),
        }
    }

    fn dispatch(&mut self, method: &str, p: &Value) -> ResultValue {
        match method {
            "ping" => Ok(json!({})),
            "initialize" if self.agent.is_none() => {
                let asked = p["protocolVersion"].as_str().ok_or(INVALID)?;
                let version = match asked {
                    "2024-11-05" | "2025-03-26" | "2025-06-18" => asked,
                    _ => VERSION,
                };
                let name = p["clientInfo"]["name"]
                    .as_str()
                    .filter(|v| label(v))
                    .unwrap_or("MCP");
                self.agent = Some(name.to_string());
                Ok(
                    json!({"protocolVersion":version,"capabilities":{"tools":{},"resources":{}},
                    "serverInfo":{"name":"shiftapp","version":env!("CARGO_PKG_VERSION")},"instructions":INSTRUCTIONS}),
                )
            }
            _ if !self.ready => Err((-32002, "Initialize the session first")),
            "tools/list" => Ok(json!({"tools":tools()})),
            "resources/list" => Ok(
                json!({"resources":[{"uri":skill::URI,"name":"shiftapp","mimeType":"text/markdown"}]}),
            ),
            "resources/templates/list" => Ok(json!({"resourceTemplates":[]})),
            "resources/read" if p["uri"] == skill::URI => Ok(
                json!({"contents":[{"uri":skill::URI,"mimeType":"text/markdown","text":skill::TEXT}]}),
            ),
            "resources/read" => Err((-32002, "Unknown resource")),
            "tools/call" => self.tool(p),
            _ => Err((-32601, "Unknown method")),
        }
    }

    fn tool(&self, p: &Value) -> ResultValue {
        let args = p.get("arguments").cloned().unwrap_or_else(|| json!({}));
        let empty = args.as_object().ok_or(INVALID)?.is_empty();
        let command = match p["name"].as_str().ok_or(INVALID)? {
            "get_skill" if empty => {
                return Ok(json!({"content":[{"type":"text","text":skill::TEXT}]}));
            }
            "get_status" if empty => Command::Status,
            "keep_awake" => Command::Awake {
                change: serde_json::from_value(args).map_err(|_| INVALID)?,
            },
            "request_resources" => Command::Request {
                task: serde_json::from_value(args).map_err(|_| INVALID)?,
            },
            "release_resources" if args.as_object().is_some_and(|o| o.len() == 1) => {
                Command::Release {
                    job: args["job"].as_str().ok_or(INVALID)?.into(),
                }
            }
            _ => return Err(INVALID),
        };
        let packet = Packet {
            owner: self.owner.clone(),
            agent: self.agent.clone().ok_or(INVALID)?,
            command,
        };
        let response=channel::call(&self.dir,&packet).unwrap_or_else(|_|json!({
            "decision":"defer","error":"unavailable","reason":"Open ShiftApp and enable MCP. Do not poll."}));
        Ok(
            json!({"isError":response.get("error").is_some(),"content":[{"type":"text","text":response.to_string()}],"structuredContent":response}),
        )
    }
}

fn tools() -> [Value; 5] {
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({
        "name":name,"description":description,"inputSchema":{
            "type":"object","properties":properties,"required":required,"additionalProperties":false}})
    };
    let label = json!({"type":"string","minLength":1,"maxLength":64,"description":"Short slug only. No command, path, prompt or credentials."});
    [
        tool(
            "get_skill",
            "Read SKILL.md once if missing locally. Save per user for all projects.",
            json!({}),
            &[],
        ),
        tool(
            "get_status",
            "Read shared keep-awake timer in awake, mode, CPU, RAM, drive C and recent incidents in guard. Do not poll or call before a resource request.",
            json!({}),
            &[],
        ),
        tool(
            "keep_awake",
            "Only on explicit user request. Prevent automatic idle sleep, not manual sleep or shutdown. Shared tray timer. start replaces with minutes, extend adds minutes to an active deadline (max 7 days total remaining), until replaces with next local HH:MM. indefinite and stop take no other fields. Check via get_status, never retry an extension blindly.",
            json!({
                "action":{"type":"string","enum":["start","extend","until","indefinite","stop"]},
                "minutes":{"type":"integer","minimum":1,"maximum":10080},
                "time":{"type":"string","pattern":"^([01][0-9]|2[0-3]):[0-5][0-9]$"}
            }),
            &["action"],
        ),
        tool(
            "request_resources",
            "Reserve up to 30 min per job. On defer do not start. Enforce workers. If ticket is present, invoke the local ShiftApp runner once with --run <ticket> -- <executable> <args> for overload protection. Release in finally. Use a fresh job per run.",
            json!({
              "job":label,"project":label,"operation":{"type":"string","enum":["check","build","test","docker_build","docker_start"]},
              "workers":{"type":"integer","minimum":1,"maximum":256},
              "ram_mib":{"type":"integer","minimum":1,"maximum":1048576,"description":"Peak total memory of this job, MiB"},
              "adjustable":{"type":"boolean","description":"Only true if the runner can enforce the returned worker count"}
            }),
            &["job", "project", "operation", "workers", "ram_mib"],
        ),
        tool(
            "release_resources",
            "Release after completion, failure or cancellation in the same session.",
            json!({"job":label}),
            &["job"],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handshake_offline_skill_and_safe_refusal() {
        let mut s = Session::new(
            "test".into(),
            std::env::temp_dir().join(channel::identifier().unwrap()),
        );
        let call = |s: &mut Session, m: &str, p: Value| {
            s.reply(
                json!({"jsonrpc":"2.0","id":"x","method":m,"params":p})
                    .to_string()
                    .as_bytes(),
            )
            .unwrap()
        };
        assert!(call(&mut s, "tools/list", json!({})).get("error").is_some());
        assert_eq!(
            call(
                &mut s,
                "initialize",
                json!({"protocolVersion":"2025-06-18"})
            )["result"]["protocolVersion"],
            "2025-06-18"
        );
        assert_eq!(
            s.reply(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            None
        );
        assert_eq!(
            call(&mut s, "tools/list", json!({}))["result"]["tools"]
                .as_array()
                .unwrap()
                .len(),
            5
        );
        for args in [
            json!({"action":"stop","minutes":1}),
            json!({"action":"until"}),
            json!({"action":"start","minutes":-1}),
            json!({"action":"auto"}),
        ] {
            assert_eq!(
                call(
                    &mut s,
                    "tools/call",
                    json!({"name":"keep_awake","arguments":args})
                )["error"]["code"],
                -32602
            );
        }
        assert_eq!(
            call(&mut s, "resources/read", json!({"uri":skill::URI}))["result"]["contents"][0]["text"],
            skill::TEXT
        );
        assert_eq!(
            call(&mut s, "tools/call", json!({"name":"get_status"}))["result"]["isError"],
            true
        );
        assert_eq!(
            call(
                &mut s,
                "tools/call",
                json!({"name":"get_skill","arguments":{"path":"hidden"}})
            )["error"]["code"],
            -32602
        );
        assert_eq!(s.reply(b"!").unwrap()["error"]["code"], -32700);
    }
}
