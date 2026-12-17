//! Each panel connection owns its last scan. It can request a native question,
//! never supply an approval or an executable, path or argument to close.
use super::bridge::Answer;
use crate::{
    approval::{self, Approval},
    forgotten::{self, Finding},
    window,
};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, OnceLock,
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};

struct Scan {
    items: Vec<Finding>,
    at: Instant,
}

impl Scan {
    fn find(&self, pid: u32, creation: &str) -> Option<Finding> {
        if self.at.elapsed() > Duration::from_secs(300) {
            return None;
        }
        self.items
            .iter()
            .find(|s| s.pid == pid && s.creation.to_string() == creation && s.root.is_some())
            .cloned()
    }
}

#[derive(Default)]
pub(super) struct Catalog {
    revision: u32,
    latest: Option<Arc<OnceLock<Scan>>>,
    prompt: Option<Receiver<(Option<Approval>, Answer)>>,
}

impl Catalog {
    pub fn load(&mut self, answer: Answer, read_only: bool) {
        if self.latest.as_ref().is_some_and(|s| s.get().is_none()) || self.prompt.is_some() {
            answer.send(Err("Дождись окончания проверки.".into()));
            return;
        }
        self.revision = self.revision.wrapping_add(1);
        let scan = self.revision;
        let slot = Arc::new(OnceLock::new());
        self.latest = Some(slot.clone());
        let reply = answer.clone();
        // Sampling must never queue ahead of a hotkey or restoration.
        let job = thread::Builder::new()
            .name("panel-servers".into())
            .spawn(move || {
                let result = forgotten::scan();
                let data = result
                    .as_ref()
                    .map(|items| {
                        let mut rows = json!(items);
                        for (row, server) in rows.as_array_mut().unwrap().iter_mut().zip(items) {
                            row["creation"] = Value::String(server.creation.to_string());
                        }
                        json!({"scan":scan,"read_only":read_only,"items":rows})
                    })
                    .map_err(Clone::clone);
                let _ = slot.set(Scan {
                    items: result.unwrap_or_default(),
                    at: Instant::now(),
                });
                reply.send(data);
            });
        if let Err(e) = job {
            self.latest = None;
            answer.send(Err(e.to_string()));
        }
    }

    fn find(&self, scan: u32, pid: u32, creation: &str) -> Option<Finding> {
        if self.prompt.is_some() || scan != self.revision {
            return None;
        }
        self.latest.as_ref()?.get()?.find(pid, creation)
    }

    pub fn ask(&mut self, scan: u32, pid: u32, creation: &str, address: isize, answer: Answer) {
        let Some(item) = self.find(scan, pid, creation) else {
            answer.send(Err(
                "Список устарел. Обнови его и проверь сервер ещё раз.".into()
            ));
            return;
        };
        let (send, recv) = mpsc::channel();
        let reply = answer.clone();
        let job = thread::Builder::new()
            .name("server-confirmation".into())
            .spawn(move || {
                if send.send((approval::ask(item), reply)).is_ok() {
                    window::notify(address, window::UI_REQUEST);
                }
            });
        match job {
            Ok(_) => self.prompt = Some(recv),
            Err(e) => answer.send(Err(e.to_string())),
        }
    }

    pub fn answered(&mut self) -> Option<(Option<Approval>, Answer)> {
        let reply = self.prompt.as_ref()?.try_recv().ok()?;
        self.prompt = None;
        Some(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approval::tests::fixture;

    #[test]
    fn only_the_exact_server_in_the_latest_scan_can_open_a_dialog() {
        let mut catalog = Catalog::default();
        assert!(catalog.find(0, 20, "55").is_none());
        let mut server = fixture();
        server.creation = 134216130449999999;
        let mut unknown = fixture();
        unknown.root = None;
        unknown.pid = 21;
        catalog.revision = 7;
        catalog.latest = Some(Arc::new(OnceLock::from(Scan {
            items: vec![server, unknown],
            at: Instant::now(),
        })));
        let created = "134216130449999999";
        assert!(catalog.find(7, 20, created).is_some());
        assert!(catalog.find(6, 20, created).is_none());
        assert!(catalog.find(7, 21, "55").is_none());
        assert!(catalog.find(7, 20, "134216130450000000").is_none());
        assert!(catalog.find(7, 22, created).is_none());
        catalog.latest = Some(Arc::new(OnceLock::new()));
        assert!(catalog.find(7, 20, created).is_none());
    }

    #[test]
    fn stale_scans_do_not_authorize_prompts() {
        let old = Scan {
            items: vec![fixture()],
            at: Instant::now() - Duration::from_secs(301),
        };
        assert!(old.find(20, "55").is_none());
    }
}
