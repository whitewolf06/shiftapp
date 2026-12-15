use crate::config::Config;
use shift_core::profile::Engine;
use std::process::{Child, Command, Stdio};

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Choose(u32, u64),
    Work,
    Game,
    Toggle,
    Demo,
    Exit,
}

#[derive(Default)]
pub struct State {
    pub target: Option<u32>,
    pub active: bool,
    pub demo: bool,
    pub error: Option<String>,
    pub closing: bool,
}

pub struct Session {
    engine: Engine,
    sample: Option<Child>,
}

impl Session {
    pub fn open(config: &Config) -> (Self, State) {
        let mut session = Self {
            engine: Engine::new(config.dir.clone()),
            sample: None,
        };
        let result = session.engine.recover().and_then(|()| {
            if let Some(pid) = config.pid {
                session.engine.select(pid)?;
            }
            Ok(())
        });
        let state = session.snapshot(result, false);
        (session, state)
    }

    fn snapshot(&self, result: Result<(), String>, closing: bool) -> State {
        State {
            target: self.engine.target(),
            active: self.engine.active(),
            demo: self.sample.is_some(),
            error: result.err(),
            closing,
        }
    }

    pub fn apply(&mut self, action: Action) -> State {
        use Action::*;
        let result = match action {
            Choose(pid, time) => self
                .engine
                .select_checked(pid, time)
                .map(|()| self.sample = None),
            Work | Exit => self.engine.work(),
            Game => self.engine.game(),
            Toggle if self.engine.active() => self.engine.work(),
            Toggle => self.engine.game(),
            Demo => self.select_demo(),
        };
        self.snapshot(result, matches!(action, Exit))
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
