use crate::approval::Approval;
use crate::config::Config;
use crate::projects::Selection;
use shift_core::profile::Engine;
use std::process::{Child, Command, Stdio};

#[derive(Debug)]
pub enum Action {
    Choose(Selection),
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
    sample: Option<Child>,
    label: Option<String>,
    recovering: bool,
}

impl Session {
    pub fn open(config: &Config) -> (Self, State) {
        let mut session = Self {
            engine: Engine::new(config.dir.clone()),
            sample: None,
            label: None,
            recovering: true,
        };
        let recovered = session.engine.recover();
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
        let title = match members.as_slice() {
            [] => "Выберите проект или процесс".into(),
            [(pid, _)] if self.sample.is_some() => format!("Тестовый процесс · PID {pid}"),
            [(pid, _)] => format!("{} · PID {pid}", self.label.as_deref().unwrap_or("Процесс")),
            _ => format!(
                "{} · процессов {}",
                self.label.as_deref().unwrap_or("Группа"),
                members.len()
            ),
        };
        State {
            target: self.engine.target(),
            pending_count: self.engine.pending_count(),
            members,
            title,
            active: self.engine.active(),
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
            Choose(group) => self.choose(group),
            Finish(_) if self.engine.active() || self.recovering => {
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
            Work | Exit => self.engine.work(),
            Game => self.engine.game(),
            Toggle if self.engine.active() => self.engine.work(),
            Toggle => self.engine.game(),
            Demo => self.select_demo(),
        };
        self.finish_recovery();
        State {
            completed,
            ..self.snapshot(result, closing)
        }
    }

    fn finish_recovery(&mut self) {
        // Recovering an old journal is never consent to select that project again.
        if self.recovering && self.engine.clear_selection().is_ok() {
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
        if self.engine.active() {
            let _ = self.engine.work();
        }
        if let Some(mut child) = self.sample.take() {
            // The dedicated child blocks on stdin until the only writer goes away.
            drop(child.stdin.take());
            let _ = child.wait();
        }
    }
}
