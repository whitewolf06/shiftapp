//! One writer for diagnostics. Idle means a blocking receive, no timer or GPU handle.
mod drive;
mod frames;
mod gpu;
mod history;
mod incidents;
mod preview;
pub(crate) use preview::preview;
mod recorder;
mod sensors;
mod storage;
mod temperature;

pub(crate) use sensors::{snapshot::Snapshot, wsl};

use crate::session::State;
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
};

#[derive(Default, Clone, Serialize)]
pub(crate) struct Status {
    pub recording: bool,
    pub automatic: bool,
    pub auto: bool,
    #[serde(flatten)]
    usage: storage::Usage,
    limit: u64,
    samples: u64,
    marks: u64,
    latest: Option<recorder::Sample>,
    fps_permission: Option<String>,
    pub error: Option<String>,
    #[serde(skip)]
    generation: u64,
}

#[derive(Clone)]
struct Context {
    meters: crate::agent_hub::Dashboard,
    game: bool,
    members: Vec<(u32, u64)>,
    rules: Option<Arc<sensors::Rules>>,
}
impl From<&State> for Context {
    fn from(s: &State) -> Self {
        Self {
            game: s.active,
            meters: s.agents.clone(),
            members: s
                .members
                .iter()
                .chain(&s.apps.low)
                .chain(&s.apps.eco)
                .copied()
                .collect(),
            rules: s.active.then(|| Arc::new(sensors::Rules::from(s))),
        }
    }
}

impl Context {
    fn docker(&self) -> Option<Arc<crate::docker::stats::outside::Rules>> {
        self.rules.as_ref().map(|rules| rules.docker.clone())
    }
}

enum Message {
    Start(u64, Context),
    Context(Context),
    Stop(u64),
    Mark,
    Flush(Sender<()>),
    Recent(
        Option<u64>,
        usize,
        Box<dyn FnOnce(Result<serde_json::Value, String>) + Send>,
    ),
}

type Shared = Arc<Mutex<Status>>;
pub struct Diagnostics {
    path: PathBuf,
    status: Shared,
    tx: Option<Sender<Message>>,
    worker: Option<JoinHandle<()>>,
}

impl Diagnostics {
    pub fn new(root: &Path) -> Self {
        let path = root.join("diagnostics");
        let status = Arc::new(Mutex::new(Status {
            auto: root.join("diagnostics-auto").is_file(),
            limit: storage::LIMIT,
            ..Status::default()
        }));
        let (tx, rx) = mpsc::channel();
        let shared = status.clone();
        let dir = path.clone();
        let worker = thread::Builder::new()
            .name("diagnostics".into())
            .spawn(move || recorder::listen(dir, rx, shared))
            .ok();
        if worker.is_none() {
            status.lock().unwrap().error = Some("Не удалось запустить диагностику.".into());
        }
        Self {
            path,
            status,
            tx: Some(tx),
            worker,
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    fn send(&self, message: Message) {
        if self.tx.as_ref().unwrap().send(message).is_err() {
            let mut s = self.status.lock().unwrap();
            s.recording = false;
            s.automatic = false;
            s.error = Some("Диагностика недоступна. Перезапусти ShiftApp.".into());
        }
    }

    pub fn start(&self, state: &State, automatic: bool) {
        let mut s = self.status.lock().unwrap();
        if s.recording {
            return;
        }
        s.recording = true;
        s.automatic = automatic;
        s.generation += 1;
        s.error = None;
        s.latest = None;
        s.fps_permission = None;
        s.samples = 0;
        s.marks = 0;
        let id = s.generation;
        drop(s);
        self.send(Message::Start(id, state.into()));
    }

    pub fn mark(&self) -> Result<(), String> {
        if !self.status.lock().unwrap().recording {
            return Err("Сначала включи запись диагностики.".into());
        }
        self.send(Message::Mark);
        Ok(())
    }

    pub fn recent(
        &self,
        session: Option<u64>,
        after: usize,
        respond: impl FnOnce(Result<serde_json::Value, String>) + Send + 'static,
    ) {
        self.send(Message::Recent(session, after, Box::new(respond)));
    }

    pub fn history(
        &self,
        file: Option<String>,
        at: Option<usize>,
        wide: bool,
        respond: impl FnOnce(Result<serde_json::Value, String>) + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.send(Message::Flush(tx));
        let dir = self.path.clone();
        thread::spawn(move || {
            let result = rx
                .recv_timeout(std::time::Duration::from_secs(3))
                .map_err(|_| "Запись занята. Повтори чуть позже.".to_string())
                .and_then(|_| {
                    history::read(&dir, file.as_deref(), at, wide)
                        .map_err(|e| format!("Не удалось прочитать журнал. {e}"))
                });
            respond(result);
        });
    }

    pub fn stop(&self) {
        let mut s = self.status.lock().unwrap();
        if !s.recording {
            return;
        }
        s.recording = false;
        s.automatic = false;
        s.fps_permission = None;
        s.latest = None;
        let id = s.generation;
        drop(s);
        self.send(Message::Stop(id));
    }

    pub fn profile(&self, before: &State, after: &State) {
        let s = self.status();
        if after.closing || (s.automatic && !after.active) {
            self.stop();
        } else if s.recording {
            if before.active != after.active {
                self.status.lock().unwrap().latest = None;
            }
            self.send(Message::Context(after.into()));
        } else if !before.active && after.active && after.error.is_none() && s.auto {
            self.start(after, true);
        }
    }

    pub fn set_auto(&self, on: bool) -> Result<(), String> {
        let flag = self.path.with_file_name("diagnostics-auto");
        let result = if on {
            fs::File::create_new(&flag).map(drop)
        } else {
            fs::remove_file(&flag)
        };
        if let Err(e) = result
            && (on && !flag.is_file() || !on && e.kind() != std::io::ErrorKind::NotFound)
        {
            return Err(format!("Не удалось сохранить настройку записи. {e}"));
        }
        self.status.lock().unwrap().auto = on;
        Ok(())
    }

    pub fn folder(&self) -> Result<(), String> {
        use windows::{
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
            core::{HSTRING, w},
        };
        storage::ensure_dir(&self.path).map_err(|e| format!("Не удалось создать папку. {e}"))?;
        let dir = HSTRING::from(self.path.as_os_str());
        // SAFETY: the fixed verb and the application-owned directory live through
        // ShellExecuteW. No command line, arguments or paths arrive from the panel.
        let result = unsafe { ShellExecuteW(None, w!("open"), &dir, None, None, SW_SHOWNORMAL) };
        if result.0 as isize <= 32 {
            return Err("Не удалось открыть папку диагностики.".into());
        }
        Ok(())
    }
}

impl Drop for Diagnostics {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests;
