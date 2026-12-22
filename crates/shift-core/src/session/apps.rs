//! One writer, separate opt-in rules and recovery. No background task in Work.
mod journal;
#[cfg(test)]
mod tests;
use super::settings;
use crate::targets::apps::{self, Key, Mode, Rule, Scanner, Scope, label};
use journal::Entry;
use serde::Serialize;
use shift_core::profile::Report;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const NAME: &str = "applications-v1.json";
const JOURNAL: &str = "applications-recovery-v1.json";
const INTERVAL: Duration = Duration::from_millis(1500);

#[derive(Default, Serialize)]
pub(crate) struct Status {
    pub rules: Vec<Rule>,
    pub pending: usize,
    pub applied: std::collections::BTreeMap<PathBuf, usize>,
    #[serde(skip)]
    pub low: Vec<Key>,
    #[serde(skip)]
    pub eco: Vec<Key>,
}

#[derive(Default)]
pub(super) struct Manager {
    pub report: Report,
    dir: PathBuf,
    scope: Scope,
    rules: Vec<Rule>,
    pending: Vec<Entry>,
    confirmed: BTreeSet<Key>,
    seen: BTreeSet<Key>,
    scan: Scanner,
    due: Option<Instant>,
    recovering: bool,
    dirty: bool,
    paused: bool,
}

fn conflict(rules: &[Rule], games: &[PathBuf]) -> bool {
    rules.iter().any(|r| {
        games
            .iter()
            .any(|p| p.to_string_lossy().to_lowercase() == r.path.to_string_lossy().to_lowercase())
    })
}

impl Manager {
    pub fn new(dir: &Path, isolated: bool) -> Self {
        Self {
            scope: Scope::new(dir, isolated),
            dir: dir.to_owned(),
            recovering: true,
            ..Default::default()
        }
    }

    pub fn load(&mut self, games: &[PathBuf]) -> Result<(), String> {
        let rules = settings::load::<Vec<Rule>>(&self.dir, NAME)?;
        self.validate(&rules, games)?;
        self.rules = rules;
        Ok(())
    }
    fn validate(&self, rules: &[Rule], games: &[PathBuf]) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        if rules.len() > apps::MAX_RULES
            || rules.iter().any(|r| {
                !self.scope.accepts(&r.path)
                    || !seen.insert(r.path.to_string_lossy().to_lowercase())
            })
        {
            return Err("Выбери до 32 поддерживаемых приложений без повторов.".into());
        }
        if conflict(rules, games) {
            return Err("Игра из списка автоматики не может быть фоновым приложением.".into());
        }
        Ok(())
    }
    pub fn check_games(&self, games: &[PathBuf]) -> Result<(), String> {
        if conflict(&self.rules, games) {
            return Err("Сначала убери фоновое правило для этой игры.".into());
        }
        Ok(())
    }
    pub fn configure(&mut self, rules: Vec<Rule>, games: &[PathBuf]) -> Result<(), String> {
        self.validate(&rules, games)?;
        // Validate new choices against the live inventory, including same-name installations.
        if rules.iter().any(|r| !self.rules.contains(r)) {
            let live = self.scope.inventory(false, &self.rules)?;
            for rule in rules.iter().filter(|r| !self.rules.contains(r)) {
                if !live
                    .iter()
                    .any(|item| item.path == rule.path && (rule.mode != Mode::Eco || item.eco))
                {
                    return Err(
                        "Приложение закрылось или настройка недоступна. Обнови список.".into(),
                    );
                }
            }
        }
        settings::store(&self.dir, NAME, &rules)?;
        self.rules = rules;
        Ok(())
    }
    pub fn status(&self) -> Status {
        let mut s = Status {
            rules: self.rules.clone(),
            pending: self.pending.len(),
            ..Default::default()
        };
        for e in &self.pending {
            if self.confirmed.contains(&e.key) {
                *s.applied.entry(e.path.clone()).or_default() += 1;
                match e.original.mode() {
                    Mode::Low => s.low.push(e.key),
                    Mode::Eco => s.eco.push(e.key),
                }
            }
        }
        s
    }
    pub fn enabled(&self) -> bool {
        !self.rules.is_empty()
    }
    pub fn active(&self) -> bool {
        self.due.is_some()
            || !self.pending.is_empty()
            || self.dirty
            || self.paused
            || self.recovering
    }
    pub fn recovered(&self) -> bool {
        !self.recovering && !self.active()
    }
    pub fn delay(&self) -> Option<Duration> {
        self.due
            .map(|t| t.saturating_duration_since(Instant::now()))
    }
    pub fn start(&mut self) -> Result<(), String> {
        if !self.enabled() {
            return Ok(());
        }
        self.due = Some(Instant::now() + INTERVAL);
        self.refresh().map(|_| ())
    }
    pub fn poll(&mut self) -> Option<Result<(), String>> {
        if !self.delay()?.is_zero() {
            return None;
        }
        self.due = Some(Instant::now() + INTERVAL);
        match self.refresh() {
            Ok(false) => None,
            Ok(true) => Some(Ok(())),
            Err(e) => {
                self.due = None;
                self.paused = true;
                Some(Err(format!(
                    "{e} Наблюдение за приложениями остановлено. Вернись в «Работу» и повтори переключение."
                )))
            }
        }
    }

    fn refresh(&mut self) -> Result<bool, String> {
        let rules = &self.rules;
        let current = self.scan.keys(|name| {
            rules
                .iter()
                .any(|r| label(&r.path).eq_ignore_ascii_case(name))
        })?;
        if self.seen == current {
            return Ok(false);
        }
        let mut next: Vec<_> = self
            .pending
            .iter()
            .filter(|e| current.contains(&e.key))
            .cloned()
            .collect();
        let mut edits = Vec::new();
        for &key in current.difference(&self.seen) {
            let Some(h) = self.scan.open(key, true) else {
                self.report.add(
                    format!("PID {}", key.0),
                    Err("Нет доступа или процесс завершился"),
                );
                continue;
            };
            let Some(rule) = rules.iter().find(|r| r.path == h.path) else {
                continue;
            };
            let target = format!("{} · {}", label(&h.path), key.0);
            match h.original(rule.mode) {
                Ok(Some(original)) => {
                    next.push(Entry {
                        key,
                        path: h.path.clone(),
                        original,
                    });
                    edits.push((h, key, target, original));
                }
                Ok(None) => self.report.add(target, Ok("Настройка уже действовала")),
                Err(e) => self.report.add(target, Err(e)),
            }
        }
        if next != self.pending {
            settings::store(&self.dir, JOURNAL, &next)?;
            self.pending = next;
        }
        self.confirmed.retain(|key| current.contains(key));
        self.seen = current;
        self.apply_prepared(edits)?;
        Ok(true)
    }

    fn apply_prepared(
        &mut self,
        edits: Vec<(apps::Handle, Key, String, apps::Original)>,
    ) -> Result<(), String> {
        for (h, key, target, original) in edits {
            match h.apply(original) {
                Ok(()) => {
                    self.confirmed.insert(key);
                    self.report.add(
                        target,
                        Ok(match original.mode() {
                            Mode::Low => "Приоритет снижен",
                            Mode::Eco => "Включён EcoQoS",
                        }),
                    );
                }
                Err(apps::ApplyError::Unconfirmed) => {
                    self.report
                        .add(target, Err("Не удалось подтвердить изменение"));
                }
                Err(apps::ApplyError::Unchanged(e)) => {
                    // A manual edit between preparation and the write is not ours to undo.
                    self.pending.retain(|entry| entry.key != key);
                    self.dirty = true;
                    self.report.add(target, Err(e));
                }
            }
        }
        if self.dirty {
            settings::store(&self.dir, JOURNAL, &self.pending)?;
            self.dirty = false;
        }
        Ok(())
    }
}
