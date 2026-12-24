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

pub enum Scope {
    Projects(BTreeSet<PathBuf>),
    NodeExcept(BTreeSet<PathBuf>),
}

impl Scope {
    fn candidate(&self, name: &str) -> bool {
        match self {
            Self::Projects(_) => task::candidate(name),
            Self::NodeExcept(_) => name == "node.exe",
        }
    }

    fn allows(&self, root: &std::path::Path) -> bool {
        match self {
            Self::Projects(roots) => roots.contains(root),
            Self::NodeExcept(except) => !except
                .iter()
                .any(|p| p.as_os_str().eq_ignore_ascii_case(root.as_os_str())),
        }
    }
}

#[derive(Default)]
pub struct Changes {
    pub started: Vec<Key>,
    pub ended: Vec<Key>,
}

pub(crate) type Notify = std::sync::Arc<dyn Fn() + Send + Sync>;

struct Publisher {
    tx: Option<mpsc::SyncSender<Result<Changes, String>>>,
    notify: Option<Notify>,
}

impl Publisher {
    fn signal(&self) {
        if let Some(notify) = &self.notify {
            notify()
        }
    }

    fn publish(&self, batch: Result<Changes, String>) -> bool {
        if self.tx.as_ref().unwrap().send(batch).is_err() {
            return false;
        }
        self.signal();
        true
    }
}

impl Drop for Publisher {
    fn drop(&mut self) {
        // Signal after disconnect, including an unexpected scanner exit.
        self.tx.take();
        self.signal()
    }
}

pub struct Monitor {
    changes: Receiver<Result<Changes, String>>,
    _stop: Sender<()>,
    disconnected: bool,
}

impl Monitor {
    pub fn start(scope: Scope, selected: Vec<Key>, notify: Option<Notify>) -> Result<Self, String> {
        let (tx, changes) = mpsc::sync_channel(1);
        let out = Publisher {
            tx: Some(tx),
            notify,
        };
        let (stop, cancel) = mpsc::channel::<()>();
        let owner = identity::current()?;
        thread::Builder::new()
            .name("build-watch".into())
            .spawn(move || {
                let mut scan = Scan {
                    owner,
                    scope,
                    tracked: selected.iter().copied().collect(),
                    known: selected.into_iter().collect(),
                    retries: HashMap::new(),
                    snapshot: Snapshot::default(),
                };
                let mut failed = false;
                let mut quiet = 0;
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
                                "Не удалось проверить процессы. Повторяем проверку.".to_string()
                            ))
                        }
                    };
                    let delay = cadence(
                        &mut quiet,
                        update.is_some() || failed || !scan.retries.is_empty(),
                    );
                    if let Some(batch) = update
                        && !out.publish(batch)
                    {
                        break;
                    }
                    if !matches!(
                        cancel.recv_timeout(delay),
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

struct Scan {
    owner: identity::Owner,
    scope: Scope,
    snapshot: Snapshot,
    known: HashSet<Key>,
    tracked: HashSet<Key>,
    retries: HashMap<Key, u8>,
}

impl Scan {
    fn poll(&mut self) -> Option<Changes> {
        let list = self.snapshot.read()?;
        let mut changes = Changes::default();
        let mut live = HashSet::with_capacity(self.known.len());
        let mut path = Vec::new();
        for process in list {
            if process.session != self.owner.0 {
                continue;
            }
            let key = process.key;
            live.insert(key);
            if !self.known.insert(key) {
                continue;
            }
            let name = String::from_utf16_lossy(process.name).to_ascii_lowercase();
            if !self.scope.candidate(&name) {
                continue;
            }
            path.resize(32768, 0);
            match inspect(&name, key, &self.owner, &self.scope, &mut path) {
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
        self.retries
            .retain(|key, _| live.contains(key) && !self.known.contains(key));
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

#[test]
fn wake_follows_delivery_and_disconnect() {
    let (tx, rx) = mpsc::sync_channel(1);
    let (wake, events) = mpsc::channel();
    let publisher = Publisher {
        tx: Some(tx),
        notify: Some(std::sync::Arc::new(move || wake.send(()).unwrap())),
    };
    assert!(events.try_recv().is_err());
    assert!(publisher.publish(Ok(Changes::default())));
    events.try_recv().unwrap();
    assert!(rx.try_recv().unwrap().is_ok());
    drop(publisher);
    events.try_recv().unwrap();
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Disconnected)));
}

// Stay responsive to a burst of builds, then reduce idle system snapshots.
fn cadence(quiet: &mut u8, changed: bool) -> Duration {
    *quiet = if changed { 0 } else { quiet.saturating_add(1) };
    Duration::from_millis(if *quiet >= 8 { 1200 } else { 600 })
}

#[test]
fn quiet_projects_back_off_until_the_next_change() {
    let mut quiet = 0;
    for _ in 0..7 {
        assert_eq!(cadence(&mut quiet, false).as_millis(), 600);
    }
    assert_eq!(cadence(&mut quiet, false).as_millis(), 1200);
    assert_eq!(cadence(&mut quiet, true).as_millis(), 600);
    assert_eq!(quiet, 0);
}

fn inspect(
    name: &str,
    (pid, creation): Key,
    owner: &identity::Owner,
    scope: &Scope,
    path: &mut [u16],
) -> Option<bool> {
    let handle = identity::verified(pid, name, owner, path)?;
    if metrics::Sample::read(&handle)?.creation != creation || !metrics::eligible(&handle)? {
        return Some(false);
    }
    let dir = cwd::read(pid, creation)?;
    if !project_root(&dir).is_some_and(|p| scope.allows(&p)) {
        return Some(false);
    }
    Some(
        (matches!(scope, Scope::NodeExcept(_)) || cwd::task(pid, creation, name)?)
            && identity::alive(&handle),
    )
}

#[cfg(test)]
mod tests;
