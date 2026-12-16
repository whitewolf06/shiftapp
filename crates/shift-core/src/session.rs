use crate::approval::Approval;
use crate::config::Config;
use crate::docker;
use crate::projects::Selection;
use shift_core::profile::Engine;
use std::process::{Child, Command, Stdio};

#[derive(Debug)]
pub enum Action {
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
    pub docker: docker::Status,
    pub target: Option<u32>,
    pub members: Vec<(u32, u64)>,
    pub pending_count: usize,
    pub title: String,
    pub active: bool,
    pub error: Option<String>,
    pub completed: Option<u32>,
    pub closing: bool,
}

pub struct Session {
    engine: Engine,
    docker: docker::Manager,
    sample: Option<Child>,
    label: Option<String>,
    recovering: bool,
}

impl Session {
    pub fn open(config: &Config) -> (Self, State) {
        let mut session = Self {
            engine: Engine::new(config.dir.clone()),
            docker: docker::Manager::new(&config.dir, config.test),
            sample: None,
            label: None,
            recovering: true,
        };
        let recovered = join(session.engine.recover(), session.docker.work());
        session.finish_recovery();
        let result = recovered.and_then(|()| {
            if let Some(pid) = config.pid {
                session.engine.select(pid)?;
            }
            if let Some(root) = &config.project {
                session.choose(Selection::from_path(root, config.inventory.as_deref())?)?;
            }
            Ok(())
        });
        let state = session.snapshot(result, false);
        (session, state)
    }

    fn snapshot(&self, result: Result<(), String>, closing: bool) -> State {
        let members = self.engine.identities();
        let docker = self.docker.status();
        let title = match members.as_slice() {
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
            docker,
            target: self.engine.target(),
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
        use Action::*;
        let closing = matches!(action, Exit);
        let mut completed = None;
        let result = match action {
            Choose(_) | Docker(_) | Clear | Demo if self.active() || self.recovering => {
                Err("Сначала верни режим «Работа».".into())
            }
            Choose(group) => self.choose(group),
            Docker(entries) => self.docker.choose(entries),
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
            Clear => self.engine.clear_selection().map(|()| {
                self.label = None;
                self.sample = None;
            }),
            Game if self.recovering => {
                Err("Сначала завершите восстановление через «Работу».".into())
            }
            Work | Exit => self.work(),
            Toggle if self.active() || self.recovering => self.work(),
            Game | Toggle => self.game(),
            Demo => self.select_demo(),
        };
        self.finish_recovery();
        State {
            completed,
            ..self.snapshot(result, closing)
        }
    }

    fn active(&self) -> bool {
        self.engine.active() || self.docker.active()
    }

    fn game(&mut self) -> Result<(), String> {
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
        let windows = if self.recovering {
            self.engine.recover()
        } else {
            self.engine.work()
        };
        join(windows, self.docker.work())
    }

    fn finish_recovery(&mut self) {
        // Recovering an old journal is never consent to select that project again.
        if self.recovering
            && self.docker.recovered()
            && self.engine.require_work().is_ok()
            && self.engine.clear_selection().is_ok()
        {
            self.recovering = false;
        }
    }

    fn choose(&mut self, group: Selection) -> Result<(), String> {
        self.engine.select_group(&group.members)?;
        self.label = Some(group.label);
        self.sample = None;
        Ok(())
    }

    fn select_demo(&mut self) -> Result<(), String> {
        if self.engine.active() {
            return Err("Сначала вернитесь к работе.".into());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let child = Command::new(exe)
            .arg("--demo-child")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Не удалось запустить тестовый процесс. {e}"))?;
        self.engine.select(child.id())?;
        self.label = None;
        self.sample = Some(child);
        Ok(())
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
