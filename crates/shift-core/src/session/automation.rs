use super::{Action, Session, State, settings, startup};
use crate::targets::games::Scanner;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const NAME: &str = "games-v1.json";
const POLL: Duration = Duration::from_millis(1200);

#[derive(Default, Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rules {
    pub enabled: bool,
    pub paths: Vec<PathBuf>,
}

impl Rules {
    fn check(&self, verify: bool) -> Result<(), String> {
        if self.paths.len() > 32 || (self.paths.is_empty() && self.enabled) {
            return Err("Выбери от 1 до 32 игр.".into());
        }
        let mut seen = std::collections::HashSet::new();
        for p in &self.paths {
            if !p.is_absolute()
                || !crate::projects::on_local_drive(p)
                || !p
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                || !seen.insert(p.to_string_lossy().to_lowercase())
                || (verify && !p.is_file())
            {
                return Err(
                    "Нужен полный путь к существующему локальному .exe без повторов.".into(),
                );
            }
        }
        Ok(())
    }
}

#[derive(Default, Clone, Serialize)]
pub(crate) struct Status {
    #[serde(flatten)]
    rules: Rules,
    pub startup: bool,
    pub isolated: bool,
    pub owned: bool,
    pub held: bool,
    pub warning: Option<String>,
}

#[derive(Default)]
pub(super) struct Auto {
    pub status: Status,
    scanner: Scanner,
    due: Option<Instant>,
    misses: u8,
}
impl Auto {
    pub(super) fn paths(&self) -> &[PathBuf] {
        &self.status.rules.paths
    }
    pub fn open(dir: &Path, isolated: bool) -> Self {
        let mut a = Self::default();
        a.status.isolated = isolated;
        if !isolated {
            match startup::enabled() {
                Ok(value) => a.status.startup = value,
                Err(e) => a.status.warning = Some(e),
            }
        }
        match settings::load::<Rules>(dir, NAME).and_then(|r| r.check(false).map(|_| r)) {
            Ok(r) => a.status.rules = r,
            Err(e) => a.status.warning = Some(e),
        }
        a
    }

    pub fn configure(&mut self, dir: &Path, rules: Rules) -> Result<(), String> {
        rules.check(rules.enabled)?;
        settings::store(dir, NAME, &rules)?;
        self.status.rules = rules;
        self.resume();
        self.scanner = Scanner::default();
        Ok(())
    }

    pub fn resume(&mut self) {
        self.status.held = false;
        self.status.owned = false;
        self.misses = 0;
        self.due = None;
    }

    pub fn manual(&mut self, work: bool) {
        if self.status.rules.enabled {
            self.status.owned = false;
            self.status.held = work;
            self.misses = 0;
            self.due = None;
        }
    }

    fn decide(&mut self, present: Option<bool>, active: bool) -> Option<Action> {
        if present? {
            self.misses = 0;
            if !active && !self.status.held {
                self.status.owned = true;
                return Some(Action::Game);
            }
        } else {
            self.misses = self.misses.saturating_add(1);
            if self.misses >= 2 {
                self.status.held = false;
                if std::mem::take(&mut self.status.owned) && active {
                    return Some(Action::Work);
                }
            }
        }
        None
    }
}

impl Session {
    pub fn poll_after(&self) -> Option<Duration> {
        let standard = self.standard_delay();
        match (standard, self.apps.delay()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
    fn standard_delay(&self) -> Option<Duration> {
        if self.monitor.is_some() && self.on_builds.is_none() {
            return Some(Duration::from_millis(160));
        }
        (self.auto.status.rules.enabled && !self.recovering).then(|| {
            self.auto.due.map_or(Duration::ZERO, |t| {
                t.saturating_duration_since(Instant::now())
            })
        })
    }

    pub(super) fn detect(&mut self) -> Option<State> {
        let a = &mut self.auto;
        if !a.status.rules.enabled || self.recovering || a.due.is_some_and(|t| t > Instant::now()) {
            return None;
        }
        a.due = Some(Instant::now() + POLL);
        let present = a.scanner.running(&a.status.rules.paths);
        let previous = a.status.held;
        let active = self.active();
        let Some(action) = self.auto.decide(present, active) else {
            return (previous != self.auto.status.held).then(|| self.snapshot(Ok(()), false));
        };
        let entering = matches!(action, Action::Game);
        let mut next = self.execute(action);
        if entering && next.error.is_some() {
            self.auto.status.held = true;
            self.auto.status.owned = next.active;
            next.automation = self.auto.status.clone();
        }
        Some(next)
    }
}

#[cfg(test)]
mod tests;
