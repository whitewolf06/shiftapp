//! The panel inherits exactly two private streams. No listener, port or shared file.
use super::{docker::DockerCatalog, inventory::Catalog};
use crate::docker::{Choice, Entry};
use crate::{popup::Popup, projects::Selection, window};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{ChildStdin, ChildStdout},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Instant,
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub pid: u32,
    pub creation: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Request {
    Status,
    Pulse {
        revision: u64,
        details: bool,
    },
    Protection {
        settings: crate::guard::Settings,
    },
    Relieve,
    ReleaseLoad {
        at_ms: u64,
    },
    Trace {
        at_ms: u64,
    },
    Outside,
    AppList,
    Applications {
        rules: Vec<crate::targets::apps::Rule>,
    },
    #[serde(rename = "cancel_priority")]
    CancelPriority {
        id: String,
    },
    #[serde(rename = "work_cpu")]
    WorkCpu {
        target: u32,
    },
    Agents {
        settings: shift_core::agents::Settings,
    },
    Configure {
        rules: crate::session::Rules,
    },
    Policy {
        scope: crate::session::Scope,
        rule: crate::session::Rule,
    },
    Startup {
        on: bool,
    },
    Resume,
    Containers,
    ContainerStats,
    Docker {
        items: Vec<Choice>,
    },
    Projects,
    Choose {
        members: Vec<Member>,
        #[serde(default)]
        watch: Vec<std::path::PathBuf>,
    },
    Work,
    Game,
    Servers,
    ConfirmServer {
        scan: u32,
        pid: u32,
        creation: String,
    },
    Theme,
    Record,
    StopRecord,
    Mark,
    History {
        file: Option<String>,
        at: Option<usize>,
        #[serde(default)]
        wide: bool,
    },
    Recent {
        session: Option<u64>,
        after: usize,
    },
    AutoEnable,
    AutoDisable,
    LogFolder,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    v: u32,
    id: u64,
    request: Request,
}

#[derive(Clone)]
pub struct Answer {
    id: u64,
    tx: Sender<Value>,
}
impl Answer {
    pub fn send(self, result: Result<Value, String>) {
        let mut reply = json!({"v":1,"id":self.id});
        match result {
            Ok(data) => reply["data"] = data,
            Err(error) => reply["error"] = Value::String(error),
        }
        let _ = self.tx.send(reply);
    }
}

pub struct Message {
    pub request: Request,
    pub containers: Vec<Entry>,
    pub selection: Option<Selection>,
    pub answer: Answer,
    pub sent: Instant,
}

pub fn start(
    input: ChildStdout,
    mut output: ChildStdin,
    address: isize,
) -> std::io::Result<Receiver<Message>> {
    let (calls, rx) = mpsc::channel();
    let (tx, replies) = mpsc::channel::<Value>();
    thread::Builder::new()
        .name("panel-output".into())
        .spawn(move || {
            for reply in replies {
                if writeln!(output, "{reply}").is_err() {
                    break;
                }
            }
        })?;
    thread::Builder::new()
        .name("panel-input".into())
        .spawn(move || {
            let mut input = BufReader::new(input);
            let catalog = Arc::new(Catalog::default());
            let docker = Arc::new(DockerCatalog::default());
            loop {
                let mut line = String::new();
                if !matches!((&mut input).take(256*1024).read_line(&mut line), Ok(n) if n>0)
                    || !line.ends_with('\n')
                {
                    break;
                }
                let Ok(Envelope { v: 1, id, request }) = serde_json::from_str(&line) else {
                    continue;
                };
                let answer = Answer { id, tx: tx.clone() };
                let containers = match &request {
                    Request::Containers => {
                        docker.load(answer);
                        continue;
                    }
                    Request::ContainerStats => {
                        docker.stats(answer);
                        continue;
                    }
                    Request::Docker { items } => match docker.choose(items) {
                        Ok(chosen) => chosen,
                        Err(e) => {
                            answer.send(Err(e));
                            continue;
                        }
                    },
                    _ => Vec::new(),
                };
                let selection = match &request {
                    Request::Projects => {
                        catalog.load(answer);
                        continue;
                    }
                    Request::Choose { members, watch }
                        if !members.is_empty() || !watch.is_empty() =>
                    {
                        match catalog.selection(members, watch) {
                            Some(s) => Some(s),
                            None => {
                                answer.send(Err(
                                    "Состав процессов изменился. Обнови список и проверь выбор."
                                        .into(),
                                ));
                                continue;
                            }
                        }
                    }
                    _ => None,
                };
                if calls
                    .send(Message {
                        request,
                        containers,
                        selection,
                        answer,
                        sent: Instant::now(),
                    })
                    .is_err()
                    || !window::notify(address, window::UI_REQUEST)
                {
                    break;
                }
            }
            drop(calls);
            window::notify(address, window::UI_REQUEST);
        })?;
    Ok(rx)
}

impl crate::App {
    pub(super) fn ui_state(&mut self) -> Value {
        self.panel_status(None)
    }

    pub(super) fn panel_status(&mut self, pulse: Option<(u64, bool)>) -> Value {
        let Some(conn) = self.panel.connection.as_mut() else {
            return Value::Null;
        };
        let (cpu, ram) = conn.meters.sample();
        let s = &self.state;
        let revision = self.panel.revision;
        if let Some((known, details)) = pulse
            && known == revision
        {
            return json!({
                "partial":true, "revision":revision, "details":details,
                "busy":self.pending>0,"error":s.error,
                "light":self.popup.as_ref().is_some_and(Popup::light),
                "cpu":cpu,"ram":ram,"total_ram":conn.meters.total_ram(),
                "diagnostics":self.diagnostics.status(),"agents":s.agents.panel_snapshot(details),
                "page":conn.page,"navigation":conn.navigation
            });
        }
        let members: Vec<_> = s
            .members
            .iter()
            .map(|(pid, start)| json!({"pid":pid,"creation":start.to_string()}))
            .collect();
        json!({
            "revision":revision, "version":env!("CARGO_PKG_VERSION"),
            "watch":s.roots,"automatic":s.automatic,
            "active":s.active,"game_since":s.game_since,"busy":self.pending>0,"members":members,
            "completed":s.completed,"pending_count":s.pending_count,"title":s.title,"error":s.error,
            "light":self.popup.as_ref().is_some_and(Popup::light),"keys":&self.tray.keys[..3], "mark_key":self.tray.keys[3],
            "cpu":cpu,"ram":ram,"total_ram":conn.meters.total_ram(),
            "diagnostics":self.diagnostics.status(),"agents":s.agents.snapshot(),"apps":s.apps,
            "policies":s.policies,"docker":s.docker,"report":s.report,"automation":s.automation,
            "page":conn.page,"navigation":conn.navigation
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accept_only_panel_commands_and_decimal_identity_strings() {
        assert!(
            serde_json::from_str::<Request>(
                r#"{"kind":"docker","items":[{"id":"abc","started":"t","mode":"pause","milli":0}]}"#
            )
            .is_ok()
        );
        assert!(
            serde_json::from_str::<Request>(
                r#"{"kind":"choose","members":[{"pid":7,"creation":"134216130449999999"}]}"#
            )
            .is_ok()
        );
        assert!(matches!(
            serde_json::from_str::<Request>(r#"{"kind":"pulse","revision":3,"details":false}"#),
            Ok(Request::Pulse {
                revision: 3,
                details: false
            })
        ));
        for text in [
            r#"{"kind":"pulse","details":false}"#,
            r#"{"kind":"pulse","revision":3,"details":false,"game":true}"#,
            r#"{"kind":"docker","items":[{"id":"abc","started":"t","mode":"stop","milli":0}]}"#,
            r#"{"kind":"docker","items":[{"id":"abc","started":"t","mode":"pause","milli":0,"name":"override"}]}"#,
            r#"{"kind":"docker","items":[],"endpoint":"remote"}"#,
            r#"{"kind":"choose","members":[{"pid":7,"creation":134216130449999999}]}"#,
            r#"{"kind":"terminate","pid":55}"#,
            r#"{"kind":"confirmserver","pid":1,"creation":1,"scan":1}"#,
            r#"{"kind":"confirmserver","pid":1,"creation":"1","scan":1,"approved":true}"#,
            r#"{"kind":"exit"}"#,
        ] {
            assert!(serde_json::from_str::<Request>(text).is_err());
        }
    }
}
