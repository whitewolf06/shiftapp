//! A directory is never a wildcard. An executable name is only a cheap discovery filter.
mod desktop;
mod process;
use super::{identity, metrics};
use crate::diagnostics::Snapshot;
pub(crate) use process::{ApplyError, Handle, Original, eco_active};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::Duration,
};

pub type Key = (u32, u64);
pub const MAX_RULES: usize = 32;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Low,
    Eco,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub path: PathBuf,
    pub mode: Mode,
}

pub fn supported(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "chrome.exe"
            | "msedge.exe"
            | "firefox.exe"
            | "brave.exe"
            | "vivaldi.exe"
            | "opera.exe"
            | "code.exe"
            | "code - insiders.exe"
            | "cursor.exe"
            | "windsurf.exe"
            | "antigravity.exe"
            | "devenv.exe"
            | "idea64.exe"
            | "webstorm64.exe"
            | "pycharm64.exe"
            | "rider64.exe"
            | "goland64.exe"
            | "codex.exe"
            | "chatgpt.exe"
            | "claude.exe"
            | "postman.exe"
            | "figma.exe"
            | "obsidian.exe"
            | "notion.exe"
            | "spotify.exe"
            | "telegram.exe"
            | "discord.exe"
            | "slack.exe"
            | "ms-teams.exe"
            | "zoom.exe"
    )
}

pub fn label(path: &Path) -> &str {
    path.file_name()
        .and_then(|x| x.to_str())
        .unwrap_or_default()
}

#[derive(Clone, Default)]
pub struct Scope {
    fixture: Option<PathBuf>,
}
impl Scope {
    pub fn new(dir: &Path, isolated: bool) -> Self {
        Self {
            fixture: isolated.then(|| dir.join("shiftapp-fixture.exe")),
        }
    }
    pub fn accepts(&self, path: &Path) -> bool {
        if let Some(only) = &self.fixture {
            return path == only;
        }
        path.is_absolute()
            && path.to_str().is_some_and(|s| s.len() <= 2048)
            && (supported(label(path)) || desktop::eligible(path))
            && crate::projects::on_local_drive(path)
            && !path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            && !std::env::var_os("SystemRoot").is_some_and(|root| {
                path.to_string_lossy()
                    .to_lowercase()
                    .starts_with(&(root.to_string_lossy().to_lowercase() + r"\"))
            })
    }

    pub fn catalog(&self, saved: &[Rule]) -> Result<Vec<Item>, String> {
        static BUSY: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _sample = BUSY
            .try_lock()
            .map_err(|_| "Список приложений уже обновляется.")?;
        self.inventory(true, saved)
    }

    pub fn inventory(&self, measure: bool, saved: &[Rule]) -> Result<Vec<Item>, String> {
        let mut scan = Scanner::default();
        let mut paths = BTreeSet::new();
        if self.fixture.is_none() {
            // A window establishes one exact path. Include background workers at that
            // path, never a second installation merely sharing the same basename.
            paths.extend(saved.iter().map(|r| r.path.clone()));
            let windows = desktop::owners()?;
            for key in scan.matching(|pid, _| windows.contains(&pid))? {
                if let Some(h) = scan.open(key, false)
                    && self.accepts(&h.path)
                {
                    paths.insert(h.path);
                }
            }
        }
        let names: BTreeSet<_> = paths
            .iter()
            .map(|p| label(p).to_ascii_lowercase())
            .collect();
        let filter = |name: &str| match &self.fixture {
            Some(path) => name == label(path),
            None => supported(name) || names.contains(&name.to_ascii_lowercase()),
        };
        let mut samples = Vec::new();
        for key in scan.keys(filter)? {
            if let Some(h) = scan.open(key, false)
                && self.discovered(&h.path, &paths)
                && let Some(first) = h.sample()
            {
                samples.push((h, first));
            }
        }
        if measure && !samples.is_empty() {
            std::thread::sleep(Duration::from_millis(350));
        }
        let mut items = BTreeMap::new();
        for (h, first) in samples {
            let Some(last) = h.sample() else { continue };
            let row = items.entry(h.path.clone()).or_insert_with(|| Item {
                path: h.path.clone(),
                count: 0,
                cpu: 0.,
                ram: 0,
                eco: true,
            });
            row.count += 1;
            row.ram += h.ram();
            row.cpu += first
                .percent(&last, metrics::processors())
                .unwrap_or_default();
            row.eco &= h.eco_supported();
        }
        let mut rows = items.into_values().collect::<Vec<_>>();
        rows.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.ram.cmp(&a.ram)));
        Ok(rows)
    }

    fn discovered(&self, path: &Path, paths: &BTreeSet<PathBuf>) -> bool {
        self.accepts(path)
            && (self.fixture.is_some() || supported(label(path)) || paths.contains(path))
    }
}

#[derive(Serialize)]
pub struct Item {
    pub path: PathBuf,
    pub count: usize,
    pub cpu: f64,
    pub ram: u64,
    pub eco: bool,
}

#[derive(Default)]
pub struct Scanner {
    snapshot: Snapshot,
    owner: Option<identity::Owner>,
    path: Vec<u16>,
}
impl Scanner {
    pub fn keys(&mut self, filter: impl Fn(&str) -> bool) -> Result<BTreeSet<Key>, String> {
        self.matching(|_, name| filter(name))
    }
    fn matching(&mut self, filter: impl Fn(u32, &str) -> bool) -> Result<BTreeSet<Key>, String> {
        if self.owner.is_none() {
            self.owner = Some(identity::current()?);
        }
        let session = self.owner.as_ref().unwrap().0;
        let list = self
            .snapshot
            .read()
            .ok_or("Не удалось получить список процессов Windows.")?;
        Ok(list
            .into_iter()
            .filter(|p| {
                p.session == session
                    && p.key.0 != std::process::id()
                    && p.name.len() <= 255
                    && String::from_utf16(p.name).is_ok_and(|s| filter(p.key.0, &s))
            })
            .map(|p| p.key)
            .collect())
    }
    pub fn open(&mut self, key: Key, write: bool) -> Option<Handle> {
        let owner = self.owner.as_ref()?;
        self.path.resize(32768, 0);
        Handle::open(key, write, owner, &mut self.path)
    }
}
