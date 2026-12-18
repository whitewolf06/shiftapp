mod automation;
mod selection;
mod startup;
pub(crate) use automation::Rules;
mod settings;
use crate::approval::Approval;
use crate::config::Config;
use crate::docker;
use crate::projects::Selection;
use crate::targets::monitor::Monitor;
use shift_core::profile::Engine;
use std::process::Child;
use std::{collections::BTreeSet, path::PathBuf};

#[derive(Debug)]
pub enum Action {
    Configure(Rules),
    Startup(bool),
    Resume,
    Choose(Selection),
    Docker(Vec<docker::Entry>),
    Finish(Approval),
    Clear,
    Work,
    Game,
    Toggle,
    Demo,
    Exit,
}

#[derive(Default)]
pub struct State {
    pub automation: automation::Status,
    pub docker: docker::Status,
    pub report: Vec<shift_core::profile::Outcome>,
    pub target: Option<u32>,
    pub roots: BTreeSet<PathBuf>,
    pub automatic: usize,
    pub members: Vec<(u32, u64)>,
    pub pending_count: usize,
    pub title: String,
    pub active: bool,
    pub error: Option<String>,
    pub completed: Option<u32>,
    pub closing: bool,
}

pub struct Session {
    auto: automation::Auto,
    dir: PathBuf,
    load_settings: bool,
    engine: Engine,
    docker: docker::Manager,
    sample: Option<Child>,
    label: Option<String>,
    recovering: bool,
    roots: BTreeSet<PathBuf>,
    monitor: Option<Monitor>,
}

impl Session {
    pub fn open(config: &Config) -> (Self, State) {
        let mut session = Self {
            auto: automation::Auto::open(&config.dir, config.test),
            dir: config.dir.clone(),
            load_settings: config.pid.is_none() && config.project.is_none(),
            engine: Engine::new(config.dir.clone()),
            docker: docker::Manager::new(&config.dir, config.test),
            sample: None,
            label: None,
            recovering: true,
            roots: BTreeSet::new(),
            monitor: None,
        };
        let recovered = join(session.engine.recover(), session.docker.work());
        let recovered = join(recovered, session.finish_recovery());
        let result = recovered.and_then(|()| {
            if let Some(pid) = config.pid {
                session.engine.select(pid)?;
            }
            if let Some(root) = &config.project {
                session.choose(
                    Selection::from_path(root, config.inventory.as_deref())?,
                    false,
                )?;
            }
            Ok(())
        });
        let state = session.snapshot(result, false);
        (session, state)
    }

    fn snapshot(&self, result: Result<(), String>, closing: bool) -> State {
        let mut members = self.engine.identities();
        let tracked = self.engine.automatic();
        let automatic = tracked.len();
        members.extend(tracked);
        let docker = self.docker.status();
        let title = match members.as_slice() {
            [] if !self.roots.is_empty() => {
                format!("Проектов под наблюдением · {}", self.roots.len())
            }
            [] if docker.pending > 0 => format!("Docker · к восстановлению {}", docker.pending),
            [] if !docker.items.is_empty() => format!("Docker · выбрано {}", docker.items.len()),
            [] => "Выбери проект или контейнер".into(),
            [(pid, _)] if self.sample.is_some() => format!("Тестовый процесс · PID {pid}"),
            [(pid, _)] => format!("{} · PID {pid}", self.label.as_deref().unwrap_or("Процесс")),
            _ => format!(
                "{} · процессов {}",
                self.label.as_deref().unwrap_or("Группа"),
                members.len()
            ),
        };
        State {
            automation: self.auto.status.clone(),
            docker,
            report: self
                .engine
                .report
                .rows()
                .iter()
                .chain(self.docker.report.rows())
                .cloned()
                .collect(),
            target: self.engine.target(),
            roots: self.roots.clone(),
            automatic,
            pending_count: self.engine.pending_count(),
            members,
            title,
            active: self.active(),
            error: result.err(),
            completed: None,
            closing,
        }
    }

    pub fn apply(&mut self, action: Action) -> State {
        if matches!(action, Action::Work | Action::Game | Action::Toggle) {
            self.auto.manual(
                matches!(action, Action::Work)
                    || (matches!(action, Action::Toggle) && self.active()),
            );
        }
        self.execute(action)
    }

    fn execute(&mut self, action: Action) -> State {
        use Action::*;
        let closing = matches!(action, Exit);
        if matches!(action, Work | Toggle | Exit) || (matches!(action, Game) && !self.active()) {
            self.engine.report.clear();
            self.docker.report.clear();
        }
        let mut completed = None;
        let result = match action {
            Configure(_) | Resume | Choose(_) | Docker(_) | Clear | Demo
                if self.active() || self.recovering =>
            {
                Err("Сначала верни режим «Работа».".into())
            }
            Configure(rules) => self.auto.configure(&self.dir, rules),
            Resume => {
                self.auto.resume();
                Ok(())
            }
            Startup(on) => startup::change(on, self.auto.status.isolated)
                .map(|now| self.auto.status.startup = now),
            Choose(group) => self.choose(group, true),
            Docker(entries) => self.docker.choose_and_save(entries, |items| {
                settings::store(&self.dir, settings::DOCKER, &items)
            }),
            Finish(_) if self.active() || self.recovering => {
                Err("Завершение доступно только в режиме «Работа».".into())
            }
            Finish(approval) => self
                .engine
                .require_work()
                .and_then(|()| approval.finish())
                .map(|(pid, creation)| {
                    self.engine.forget_exited(pid, creation);
                    completed = Some(pid);
                }),
            Clear => self.clear(),
            Game if self.recovering => {
                Err("Сначала завершите восстановление через «Работу».".into())
            }
            Work | Exit => self.work(),
            Toggle if self.active() || self.recovering => self.work(),
            Game | Toggle => self.game(),
            Demo => self.select_demo(),
        };
        let result = join(result, self.finish_recovery());
        State {
            completed,
            ..self.snapshot(result, closing)
        }
    }

    fn active(&self) -> bool {
        self.engine.active() || self.docker.active() || self.monitor.is_some()
    }

    pub fn observe(&mut self) -> Option<State> {
        if let Some(state) = self.detect() {
            return Some(state);
        }
        let changes = self.monitor.as_mut()?.next()?;
        let result = changes.and_then(|c| self.engine.follow(&c.started, &c.ended));
        Some(self.snapshot(result, false))
    }

    fn game(&mut self) -> Result<(), String> {
        if self.roots.is_empty() {
            return self.apply_selection();
        }
        if self.active() {
            return Ok(());
        }
        self.engine.require_work()?;
        // A build may have finished since selection. Keep the project rule alive.
        self.engine.follow(&[], &self.engine.identities())?;
        if (self.engine.target().is_some() || self.docker.selected())
            && let Err(error) = self.apply_selection()
        {
            return join(Err(error), self.work());
        }
        match Monitor::start(self.roots.clone(), self.engine.identities()) {
            Ok(monitor) => {
                self.monitor = Some(monitor);
                Ok(())
            }
            Err(error) => join(Err(error), self.work()),
        }
    }

    fn apply_selection(&mut self) -> Result<(), String> {
        if !self.docker.selected() {
            return self.engine.game();
        }
        if self.active() {
            return Ok(());
        }
        if self.engine.target().is_some() {
            if let Err(e) = self.engine.game() {
                return join(Err(e), self.engine.work());
            }
        } else {
            self.engine.require_work()?;
        }
        if let Err(e) = self.docker.game() {
            return join(Err(e), self.engine.work());
        }
        Ok(())
    }

    fn work(&mut self) -> Result<(), String> {
        self.monitor = None;
        let windows = if self.recovering {
            self.engine.recover()
        } else {
            self.engine.work()
        };
        join(windows, self.docker.work())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Also attempt rollback on UI/worker failure. A failed restore keeps
        // the journal for the next launch.
        if self.active() {
            let _ = self.work();
        }
        if let Some(mut child) = self.sample.take() {
            // The dedicated child blocks on stdin until the only writer goes away.
            drop(child.stdin.take());
            let _ = child.wait();
        }
    }
}

fn join(first: Result<(), String>, second: Result<(), String>) -> Result<(), String> {
    match (first, second) {
        (Err(a), Err(b)) => Err(format!("{a} {b}")),
        (first, second) => first.and(second),
    }
}
