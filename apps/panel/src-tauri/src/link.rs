//! Private, inherited pipe pair. Messages can complete out of order while a
//! project sample is in progress. No public socket or executable shell API.
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{self, BufRead, Read, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

type Answer = Result<Value, String>;
type Pending = Arc<Mutex<HashMap<u64, mpsc::SyncSender<Answer>>>>;

#[derive(Clone)]
pub struct Link {
    icons: Arc<crate::icons::Catalog>,
    pending: Pending,
    id: Arc<AtomicU64>,
    output: mpsc::SyncSender<Value>,
}

impl Link {
    pub fn connect(app: tauri::AppHandle) -> Self {
        let pending: Pending = Default::default();
        let queue = pending.clone();
        let (output, stream) = mpsc::sync_channel::<Value>(16);
        thread::spawn(move || {
            for message in stream {
                let mut out = io::stdout().lock();
                if writeln!(out, "{message}")
                    .and_then(|_| out.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        thread::spawn(move || {
            let mut input = io::stdin().lock();
            loop {
                let mut line = String::new();
                if !matches!((&mut input).take(16*1024*1024).read_line(&mut line), Ok(n) if n>0)
                    || !line.ends_with('\n')
                {
                    break;
                }
                let Ok(reply) = serde_json::from_str::<Value>(&line) else {
                    break;
                };
                let Some(id) = reply["id"].as_u64().filter(|_| reply["v"] == 1) else {
                    break;
                };
                if let Some(tx) = queue.lock().unwrap().remove(&id) {
                    let result = match reply["error"].as_str() {
                        Some(e) => Err(e.to_owned()),
                        None => Ok(reply["data"].clone()),
                    };
                    let _ = tx.send(result);
                }
            }
            queue.lock().unwrap().clear();
            // The parent owns the lifetime even if it crashed or was stopped.
            app.exit(0);
        });
        Self {
            icons: Default::default(),
            pending,
            output,
            id: Arc::new(AtomicU64::new(1)),
        }
    }

    pub fn call(&self, request: Value) -> Answer {
        if request["kind"] == "appicons" {
            return Ok(self.icons.images());
        }
        let listing = request["kind"] == "applist";
        let confirm = request["kind"] == "confirmserver";
        let transition = matches!(request["kind"].as_str(), Some("game" | "work"));
        let id = self.id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::sync_channel(1);
        {
            let mut pending = self.pending.lock().unwrap();
            if pending.len() >= 16 {
                return Err("Дождись ответа ShiftApp.".into());
            }
            pending.insert(id, tx);
        }
        let result = self
            .output
            .try_send(json!({"v":1,"id":id,"request":request}))
            .map_err(|_| "Нет связи с ядром ShiftApp.".to_string())
            .and_then(|_| {
                // The native dialog waits for a human decision. A disconnect still drops the sender.
                if confirm {
                    return rx
                        .recv()
                        .unwrap_or_else(|_| Err("Нет связи с ядром ShiftApp.".into()));
                }
                rx.recv_timeout(Duration::from_secs(if transition { 30 } else { 12 }))
                    .unwrap_or_else(|_| {
                        Err(if transition {
                            "Ядро ещё не подтвердило переключение. Проверь режим в трее."
                        } else {
                            "Ядро ShiftApp не ответило вовремя. Проверь состояние в трее."
                        }
                        .into())
                    })
            });
        self.pending.lock().unwrap().remove(&id);
        if let Ok(data) = &result {
            self.icons.observe(listing, data);
        }
        result
    }
}
