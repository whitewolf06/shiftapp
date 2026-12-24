use super::{Monitor, Session, join};

impl Session {
    pub(super) fn game(&mut self) -> Result<(), String> {
        if self.active() {
            return Ok(());
        }
        self.enter()?;
        if let Err(error) = self.apps.start() {
            return join(Err(error), self.work());
        }
        Ok(())
    }

    fn enter(&mut self) -> Result<(), String> {
        if !self.active() {
            // SAFETY: Windows returns the UTC value by copy. Docker StartedAt is UTC.
            let t = unsafe { windows::Win32::System::SystemInformation::GetSystemTime() };
            self.game_since = Some(format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
                t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
            ));
        }
        if self.roots.is_empty() && !self.policies.node.enabled {
            if (self.agents.view.enabled() || self.apps.enabled())
                && self.engine.target().is_none()
                && !self.docker.selected()
                && !self.policies.docker.enabled
            {
                self.engine.require_work()?;
                self.agents.game = self.agents.view.enabled();
                return Ok(());
            }
            return self.apply_selection();
        }
        if self.active() {
            return Ok(());
        }
        self.engine.require_work()?;
        // A build may have finished since selection. Keep the project rule alive.
        self.engine.follow(&[], &self.engine.identities())?;
        if (self.engine.target().is_some()
            || self.docker.selected()
            || self.policies.docker.enabled)
            && let Err(error) = self.apply_selection()
        {
            return join(Err(error), self.work());
        }
        match Monitor::start(
            self.watch_scope(),
            self.engine.identities(),
            self.on_builds.clone(),
        ) {
            Ok(monitor) => {
                self.monitor = Some(monitor);
                Ok(())
            }
            Err(error) => join(Err(error), self.work()),
        }
    }

    fn apply_selection(&mut self) -> Result<(), String> {
        if !self.docker.selected() && !self.policies.docker.enabled {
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
        let result = if self.policies.docker.enabled {
            self.docker.pause_all(&self.policies.docker.except)
        } else {
            self.docker.game()
        };
        if let Err(e) = result {
            return join(Err(e), self.engine.work());
        }
        self.docker_rule_active = self.policies.docker.enabled;
        Ok(())
    }

    pub(super) fn work(&mut self) -> Result<(), String> {
        self.agents.game = false;
        self.monitor = None;
        self.docker_rule_active = false;
        let windows = if self.recovering {
            self.engine.recover()
        } else {
            self.engine.work()
        };
        join(join(windows, self.apps.work()), self.docker.work())
    }
}
