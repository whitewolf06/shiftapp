//! Manual choices and opt-in pause rules use verified local Docker Desktop runs.
mod api;
mod automatic;
mod http;
mod journal;
#[cfg(test)]
mod live;
mod manager;
mod pipe;
mod policy;
pub(crate) mod stats;
#[cfg(test)]
mod tests;
pub(crate) use manager::Manager;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Container {
    pub id: String,
    pub name: String,
    pub started: String,
    pub running: bool,
    pub paused: bool,
    pub nano: i64,
    pub quota: i64,
    pub period: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mode {
    Pause,
    Cpu,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Choice {
    pub id: String,
    pub started: String,
    pub mode: Mode,
    pub milli: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub original: Container,
    pub choice: Choice,
}

#[derive(Default, Clone, Serialize)]
pub(crate) struct Status {
    pub items: Vec<Choice>,
    pub pending: usize,
    #[serde(skip)]
    pub changes: Vec<Entry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Change {
    Pause,
    Resume,
    Nano(i64),
    Quota { quota: i64, period: i64 },
}

pub(crate) trait Backend: Sync {
    fn inspect(&self, ids: &[String]) -> Result<Vec<Container>, String>;
    fn apply(&self, id: &str, change: Change) -> Result<(), String>;
}

// Compose metadata is display-only. Keep it out of choices and recovery.
#[derive(Serialize)]
pub(crate) struct Listed {
    #[serde(flatten)]
    pub container: Container,
    pub project: Option<String>,
}

pub(crate) fn list() -> Result<Vec<Listed>, String> {
    api::inventory()
}

pub(crate) fn select(snapshot: &[Container], items: &[Choice]) -> Result<Vec<Entry>, String> {
    let mut seen = std::collections::HashSet::new();
    if items.len() > 64 {
        return Err("За один раз можно выбрать до 64 контейнеров.".into());
    }
    items
        .iter()
        .map(|choice| {
            if !seen.insert(&choice.id) {
                return Err("Контейнер выбран дважды.".into());
            }
            let original = snapshot
                .iter()
                .find(|c| c.id == choice.id)
                .ok_or("Обнови список контейнеров и проверь выбор.")?;
            let entry = Entry {
                original: original.clone(),
                choice: choice.clone(),
            };
            entry.validate()?;
            Ok(entry)
        })
        .collect()
}
