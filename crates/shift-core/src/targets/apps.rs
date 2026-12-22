//! A directory is never a wildcard. An executable name is only a cheap discovery filter.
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
            && supported(label(path))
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

    pub fn catalog(&self) -> Result<Vec<Item>, String> {
        static BUSY: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _sample = BUSY
            .try_lock()
            .map_err(|_| "Список приложений уже обновляется.")?;
        self.inventory(true)
    }

    pub fn inventory(&self, measure: bool) -> Result<Vec<Item>, String> {
        let mut scan = Scanner::default();
        let filter = |name: &str| match &self.fixture {
            Some(path) => name == label(path),
            None => supported(name),
        };
        let mut samples = Vec::new();
        for key in scan.keys(filter)? {
            if let Some(h) = scan.open(key, false)
                && self.accepts(&h.path)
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
        rows.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        Ok(rows)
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
                    && p.name.len() <= 64
                    && String::from_utf16(p.name).is_ok_and(|s| filter(&s))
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
