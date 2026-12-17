//! A monitor belongs to one activation. Dropping it invalidates every outstanding scan.
use super::{cwd, identity, metrics, task};
use crate::{diagnostics::Snapshot, projects::project_root};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::Duration,
};

type Key = (u32, u64);

#[derive(Default)]
pub struct Changes {
    pub started: Vec<Key>,
    pub ended: Vec<Key>,
}

pub struct Monitor {
    changes: Receiver<Result<Changes, String>>,
    _stop: Sender<()>,
    disconnected: bool,
}

impl Monitor {
    pub fn start(roots: BTreeSet<PathBuf>, selected: Vec<Key>) -> Result<Self, String> {
        let (out, changes) = mpsc::sync_channel(1);
        let (stop, cancel) = mpsc::channel::<()>();
        let owner = identity::current()?;
        thread::Builder::new()
            .name("build-watch".into())
            .spawn(move || {
                let mut scan = Scan {
                    owner,
                    roots,
                    tracked: selected.iter().copied().collect(),
                    known: selected.into_iter().collect(),
                    ..Default::default()
                };
                let mut failed = false;
                loop {
                    let update = match scan.poll() {
                        Some(change) => {
                            failed = false;
                            (!change.started.is_empty() || !change.ended.is_empty())
                                .then_some(Ok(change))
                        }
                        None if failed => None,
                        None => {
                            failed = true;
                            Some(Err(
                                "Не удалось проверить новые сборки. Повторяем проверку."
                                    .to_string(),
                            ))
                        }
                    };
                    if let Some(batch) = update
                        && out.send(batch).is_err()
                    {
                        break;
                    }
                    if !matches!(
                        cancel.recv_timeout(Duration::from_millis(600)),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
            })
            .map_err(|e| format!("Не удалось начать наблюдение за проектами. {e}"))?;
        Ok(Self {
            changes,
            _stop: stop,
            disconnected: false,
        })
    }

    pub fn next(&mut self) -> Option<Result<Changes, String>> {
        match self.changes.try_recv() {
            Ok(changes) => Some(changes),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) if self.disconnected => None,
            Err(TryRecvError::Disconnected) => {
                self.disconnected = true;
                Some(Err("Наблюдение прервано. Вернись в «Работу».".into()))
            }
        }
    }
}

#[derive(Default)]
struct Scan {
    owner: identity::Owner,
    roots: BTreeSet<PathBuf>,
    snapshot: Snapshot,
    known: HashSet<Key>,
    tracked: HashSet<Key>,
    retries: HashMap<Key, u8>,
}

impl Scan {
    fn poll(&mut self) -> Option<Changes> {
        let list = self.snapshot.read()?;
        let mut changes = Changes::default();
        let mut live = HashSet::new();
        let mut path = Vec::new();
        for process in list {
            if process.session != self.owner.0 {
                continue;
            }
            let key = process.key;
            live.insert(key);
            if self.known.contains(&key) {
                continue;
            }
            self.known.insert(key);
            let name = String::from_utf16_lossy(process.name).to_ascii_lowercase();
            if !task::candidate(&name) {
                continue;
            }
            path.resize(32768, 0);
            match inspect(&name, key, &self.owner, &self.roots, &mut path) {
                Some(true) => {
                    self.tracked.insert(key);
                    changes.started.push(key);
                }
                None => {
                    // An image can be visible before its process parameters are ready.
                    let attempts = self.retries.entry(key).or_default();
                    *attempts += 1;
                    if *attempts < 3 {
                        self.known.remove(&key);
                    }
                }
                Some(false) => {}
            }
        }
        self.retries.retain(|key, _| live.contains(key));
        self.known.retain(|key| live.contains(key));
        self.tracked.retain(|key| {
            if live.contains(key) {
                return true;
            }
            changes.ended.push(*key);
            false
        });
        Some(changes)
    }
}

fn inspect(
    name: &str,
    (pid, creation): Key,
    owner: &identity::Owner,
    roots: &BTreeSet<PathBuf>,
    path: &mut [u16],
) -> Option<bool> {
    let handle = identity::verified(pid, name, owner, path)?;
    if metrics::Sample::read(&handle)?.creation != creation || !metrics::eligible(&handle)? {
        return Some(false);
    }
    let dir = cwd::read(pid, creation)?;
    if !project_root(&dir).is_some_and(|p| roots.contains(&p)) {
        return Some(false);
    }
    Some(cwd::task(pid, creation, name)? && identity::alive(&handle))
}
