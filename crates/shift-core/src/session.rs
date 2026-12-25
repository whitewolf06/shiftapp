mod activation;
mod apps;
mod automation;
mod policies;
mod selection;
pub(crate) use policies::{Policies, Rule, Scope};
mod startup;
pub(crate) use automation::Rules;
mod settings;
mod work_cpu;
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
    Applications(Vec<crate::targets::apps::Rule>),
    Agents(shift_core::agents::Settings),
    WorkCpu(u32),
    ReportWorkLag(u64),
    Protection(crate::guard::Settings),
    Configure(Rules),
    Policy(Scope, Rule),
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
    pub apps: apps::Status,
    pub agents: crate::agent_hub::Dashboard,
    pub automation: automation::Status,
    pub docker: docker::Status,
    pub policies: Policies,
    pub report: Vec<shift_core::profile::Outcome>,
    pub target: Option<u32>,
    pub roots: BTreeSet<PathBuf>,
    pub automatic: usize,
    pub members: Vec<(u32, u64)>,
    pub applied: Vec<(u32, u64)>,
    pub game_since: Option<String>,
    pub pending_count: usize,
    pub title: String,
    pub active: bool,
    pub error: Option<String>,
    pub completed: Option<u32>,
    pub closing: bool,
}

pub struct Session {
    apps: apps::Manager,
    game_since: Option<String>,
    agents: crate::agent_hub::Hub,
    work_cpu: work_cpu::Policy,
    auto: automation::Auto,
    dir: PathBuf,
    load_settings: bool,
    engine: Engine,
    docker: docker::Manager,
    policies: Policies,
    docker_rule_active: bool,
    sample: Option<Child>,
    label: Option<String>,
    recovering: bool,
    roots: BTreeSet<PathBuf>,
    monitor: Option<Monitor>,
    pub(crate) on_builds: Option<crate::targets::monitor::Notify>,
}

impl Session {
    pub fn open(config: &Config) -> (Self, State) {
        let mut session = Self {
            apps: apps::Manager::new(&config.dir, config.test),
            game_since: None,
            agents: Default::default(),
            work_cpu: Default::default(),
            auto: automation::Auto::open(&config.dir, config.test),
            dir: config.dir.clone(),
            load_settings: config.pid.is_none() && config.project.is_none(),
            engine: Engine::new(config.dir.clone()),
            docker: docker::Manager::new(&config.dir, config.test),
            sample: None,
            policies: Policies::default(),
            docker_rule_active: false,
            label: None,
            recovering: true,
            roots: BTreeSet::new(),
            monitor: None,
            on_builds: None,
        };
        let recovered = join(session.engine.recover(), session.docker.work());
        let recovered = join(recovered, session.apps.work());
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
        let work_cpu = session.load_work_cpu();
        let agents = settings::load(&config.dir, "agents-v1.json")
            .and_then(|saved| session.agents.configure(&config.dir, saved));
        let protection = settings::load(&config.dir, "protection-v1.json")
            .map(|cfg| session.agents.view.configure_guard(cfg));
        let state = session.snapshot(
            join(join(join(result, agents), protection), work_cpu),
            false,
        );
        (session, state)
    }

    fn snapshot(&self, result: Result<(), String>, closing: bool) -> State {
        self.agents
            .restrict(self.active() || self.recovering || closing);
        let mut members = self.engine.identities();
        let tracked = self.engine.automatic();
        let automatic = tracked.len();
        members.extend(tracked);
        let mut docker = self.docker.status();
        if self.policies.docker.enabled {
            docker.items.clear();
        }
        let title = match members.as_slice() {
            [] if self.policies.any() => self.policies.label().into(),
            [] if !self.roots.is_empty() => {
                format!("Проектов под наблюдением · {}", self.roots.len())
            }
            [] if docker.pending > 0 => format!("Docker · к восстановлению {}", docker.pending),
            [] if !docker.items.is_empty() => format!("Docker · выбрано {}", docker.items.len()),
            [] if self.apps.enabled() => "Правила фоновых приложений".into(),
            [] if self.agents.view.enabled() => "Согласование задач ИИ-агентов".into(),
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
            apps: self.apps.status(),
            agents: self.agents.view.clone(),
            automation: self.auto.status.clone(),
            policies: self.policies.clone(),
            docker,
            report: self
                .engine
                .report
                .rows()
                .iter()
                .chain(self.docker.report.rows())
                .chain(self.apps.report.rows())
                .cloned()
                .collect(),
            target: self.engine.target(),
            roots: if self.policies.node.enabled {
                BTreeSet::new()
            } else {
                self.roots.clone()
            },
            automatic,
            pending_count: self.engine.pending_count(),
            applied: self.engine.applied_identities(),
            game_since: self.game_since.clone().filter(|_| self.active()),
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
            self.apps.report.clear();
        }
        let mut completed = None;
        if matches!(action, Game | Toggle | Exit) {
            self.agents.restrict(true);
        }
        let result = match action {
            Agents(cfg)
                if self.agents.view.enabled() != cfg.enabled
                    && (self.active() || self.recovering) =>
            {
                Err("Для изменения подключения вернись в «Работу».".into())
            }
            Agents(cfg) => self.configure_agents(cfg),
            WorkCpu(target) => self.set_work_cpu(target),
            ReportWorkLag(id) => self.report_work_lag(id),
            Protection(cfg) => settings::store(&self.dir, "protection-v1.json", &cfg)
                .map(|()| self.agents.view.configure_guard(cfg)),
            Applications(_) | Policy(..) | Configure(_) | Resume | Choose(_) | Docker(_)
            | Clear | Demo
                if self.active() || self.recovering =>
            {
                Err("Сначала верни режим «Работа».".into())
            }
            Policy(scope, rule) => self.set_rule(scope, rule),
            Choose(_) | Clear | Demo if self.policies.node.enabled => {
                Err("Сначала отключи общее правило Node.js.".into())
            }
            Docker(_) if self.policies.docker.enabled => {
                Err("Сначала отключи общую паузу Docker.".into())
            }
            Applications(rules) => self.apps.configure(rules, self.auto.paths()),
            Configure(rules) => self
                .apps
                .check_games(&rules.paths)
                .and_then(|()| self.auto.configure(&self.dir, rules)),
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
        self.agents.game
            || self.apps.active()
            || self.engine.active()
            || self.docker.active()
            || self.monitor.is_some()
            || self.docker_rule_active
    }

    pub fn observe(&mut self) -> Option<State> {
        if let Some(state) = self.detect() {
            return Some(state);
        }
        if let Some(result) = self.apps.poll() {
            return Some(self.snapshot(result, false));
        }
        self.observe_builds()
    }

    pub(crate) fn observe_builds(&mut self) -> Option<State> {
        let changes = self.monitor.as_mut()?.next()?;
        let result = changes.and_then(|c| self.engine.follow(&c.started, &c.ended));
        Some(self.snapshot(result, false))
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
