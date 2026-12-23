mod dialog;
mod disk;
mod history;
mod monitor;
mod pressure;
#[cfg(test)]
mod tests;

pub use history::{Events, Stage};
use history::{Incident, KEEP, Outcome, Point};
pub use monitor::{Monitor, start};
pub(crate) use pressure::Disk;
pub use pressure::Sample;
use pressure::{Cause, Change, Detector};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shift_core::agents::Budget;
use std::{
    collections::VecDeque,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Off,
    Ask,
    #[default]
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub mode: Mode,
    pub hotkey: bool,
    pub telemetry: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            hotkey: true,
            telemetry: true,
        }
    }
}

#[derive(Default)]
pub struct Guard {
    detector: Detector,
    sample: Sample,
    measured: Option<Instant>,
    pub rows: Events,
    pub error: bool,
    pub notice: Option<String>,
    pub settings: Settings,
    pub key_registered: bool,
    before: VecDeque<Point>,
    remaining: usize,
    gentle_ticks: u8,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

impl crate::App {
    pub(crate) fn relieve(&mut self) {
        self.state.agents.reset_load();
        self.monitor.changed();
    }
    pub(crate) fn pressure(&mut self) {
        let view = &self.state.agents;
        let Some(text) = view.notice() else { return };
        let Some(row) = view.guard_events().pop_front() else {
            return;
        };
        if row.stage != Stage::Watch && self.diagnostics.status().recording {
            let _ = self.diagnostics.mark();
        }
        if self.config.test {
            return;
        }
        let ask = row.stage == Stage::Pending;
        let id = row.at_ms;
        if row.stage != Stage::Watch
            && !dialog::show(
                view.clone(),
                self.hwnd.0 as isize,
                row,
                self.popup.as_ref().is_some_and(|p| p.light()),
            )
        {
            if ask && view.answer(id, false) {
                self.monitor.changed();
            }
            self.tray.warn(&text);
        }
    }
}

impl Guard {
    pub fn disk(&self) -> Option<(Instant, Disk)> {
        Some((self.measured?, self.sample.disk?))
    }
    pub fn stage(&self) -> Option<Stage> {
        self.detector
            .active
            .and_then(|_| self.rows.front().map(|r| r.stage))
    }
    pub fn snapshot(&self, count: usize) -> Value {
        json!({
            "active":self.detector.active, "stage":self.stage(),
            "sample":self.sample, "settings":self.settings,"key_registered":self.key_registered,
            "log_error":self.error,
            "incidents":self.rows.iter().take(count).map(Incident::summary).collect::<Vec<_>>()
        })
    }

    fn begin(&mut self, cause: Cause, stage: Stage, at: u64, game: bool) {
        let at_ms = at.max(self.rows.front().map_or(0, |e| e.at_ms.saturating_add(1)));
        let mut trace = Vec::new();
        if self.settings.telemetry {
            trace.extend(
                self.before
                    .iter()
                    .copied()
                    .filter(|p| p.at_ms < at && at - p.at_ms <= 15_000),
            );
            trace.push(Point {
                at_ms,
                sample: self.sample,
            });
            self.remaining = 6;
        }
        self.gentle_ticks = 0;
        self.detector.active = Some(cause);
        self.rows.push_front(Incident {
            at_ms,
            game,
            cause,
            stage,
            sample: self.sample,
            limited: 0,
            failed: 0,
            end_ms: None,
            outcome: Outcome::Active,
            trace,
            signals: self.sample.signals(game),
        });
        self.rows.truncate(KEEP);
    }

    fn finish(&mut self, at: u64, outcome: Outcome) {
        if let Some(row) = self
            .rows
            .front_mut()
            .filter(|r| r.outcome == Outcome::Active)
        {
            row.end_ms = Some(at.max(row.at_ms));
            row.outcome = outcome;
        }
        self.notice = None;
    }

    fn enforce(&mut self, budget: &mut Budget, notify: bool) {
        let stage = self.stage();
        let (limited, failed) = match stage {
            None => budget.protect(false),
            Some(Stage::Limited) => budget.protect(true),
            Some(Stage::Gentle) => budget.mitigate(true, true),
            _ => budget.watch(),
        };
        if let Some(row) = self.rows.front_mut() {
            row.failed = row.failed.max(failed);
            row.limited = row.limited.max(limited);
            if notify && stage.is_some() {
                let result = match row.stage {
                    Stage::Watch => "Действующие задачи продолжают работу.".to_owned(),
                    Stage::Skipped => "Лимит не применён.".to_owned(),
                    Stage::Pending => "Нужен ответ на запрос о снижении нагрузки.".to_owned(),
                    _ => format!("Групп с лимитом CPU — {limited}. Ошибок — {failed}."),
                };
                self.notice = Some(format!(
                    "{} · Тяжёлые заявки отложены. {result}",
                    row.cause.label()
                ));
            }
        }
    }

    pub fn configure(&mut self, cfg: Settings, budget: &mut Budget) {
        if self.settings.mode != cfg.mode && self.detector.active != Some(Cause::Manual) {
            self.release(budget, now_ms());
        }
        if !cfg.telemetry {
            self.remaining = 0;
            self.before.clear();
        }
        self.settings = cfg;
    }

    pub fn release(&mut self, budget: &mut Budget, at: u64) {
        self.finish(at, Outcome::Released);
        self.detector = Detector::default();
        self.enforce(budget, false);
    }

    pub fn manual(&mut self, budget: &mut Budget, at: u64) {
        if self.detector.active == Some(Cause::Manual) {
            return;
        }
        self.finish(at, Outcome::Released);
        self.detector.manual();
        if self.measured.is_none_or(|t| t.elapsed().as_secs() >= 4) {
            self.sample = Sample::default();
        }
        self.begin(Cause::Manual, Stage::Limited, at, budget.game);
        self.enforce(budget, true);
    }

    pub fn decide(&mut self, budget: &mut Budget, id: u64, yes: bool) -> bool {
        if self.stage() != Some(Stage::Pending) || self.rows[0].at_ms != id {
            return false;
        }
        self.rows[0].stage = if yes { Stage::Limited } else { Stage::Skipped };
        self.enforce(budget, yes);
        true
    }

    pub fn update(&mut self, sample: Sample, budget: &mut Budget, at: u64) -> bool {
        self.sample = sample;
        self.measured = Some(Instant::now());
        let mut save = false;
        let point = Point { at_ms: at, sample };
        if self.remaining > 0 {
            self.rows[0].trace.push(point);
            self.remaining -= 1;
            save = self.remaining == 0;
        }
        let mut notify = false;
        if self.settings.mode != Mode::Off || self.detector.active == Some(Cause::Manual) {
            let change = self.detector.tick(sample, budget.game);
            let risk = self.detector.risk(budget.game);
            if matches!(change, Some(Change::End | Change::Lost)) {
                self.finish(
                    at,
                    if change == Some(Change::End) {
                        Outcome::Recovered
                    } else {
                        Outcome::SensorLost
                    },
                );
                save = true;
            } else if risk
                && (matches!(change, Some(Change::Start(_))) || self.stage() == Some(Stage::Watch))
            {
                self.finish(at, Outcome::Escalated);
                let severe = sample.free_mib.is_some_and(|n| n <= 1024)
                    || sample.lag_ms.is_some_and(|n| n >= 1000);
                let stage = match self.settings.mode {
                    Mode::Ask => Stage::Pending,
                    _ if severe => Stage::Limited,
                    _ => Stage::Gentle,
                };
                self.begin(Cause::Combined, stage, at, budget.game);
                notify = true;
            } else if let Some(Change::Start(cause)) = change {
                self.begin(cause, Stage::Watch, at, budget.game);
                notify = true;
            } else if self.stage() == Some(Stage::Gentle) {
                self.gentle_ticks = if risk { self.gentle_ticks + 1 } else { 0 };
                if self.gentle_ticks >= 2 {
                    self.rows[0].stage = Stage::Limited;
                    save = true;
                }
            }
        }
        if self.settings.telemetry {
            if self.before.len() == 6 {
                self.before.pop_front();
            }
            self.before.push_back(point);
        }
        self.enforce(budget, notify);
        save || notify
    }
}
