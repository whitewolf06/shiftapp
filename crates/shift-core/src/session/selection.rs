use super::{Session, join, settings};
use crate::projects::{self, Selection};
use std::process::{Command, Stdio};

impl Session {
    pub(super) fn finish_recovery(&mut self) -> Result<(), String> {
        if self.recovering
            && self.apps.recovered()
            && self.docker.recovered()
            && self.engine.require_work().is_ok()
        {
            self.engine.clear_selection()?;
            self.recovering = false;
            if self.load_settings {
                self.load_settings = false;
                let windows = self.load_roots();
                let containers = settings::read_containers(&self.dir)
                    .and_then(|items| self.docker.choose(items));
                let apps = self.apps.load(self.auto.paths());
                return join(join(windows, containers), join(self.load_policies(), apps));
            }
        }
        Ok(())
    }

    fn load_roots(&mut self) -> Result<(), String> {
        let roots = settings::read_projects(&self.dir)?;
        let members = projects::saved_members(&roots)?;
        if !members.is_empty() {
            self.engine.select_group(&members)?;
        }
        self.roots = roots;
        if !self.roots.is_empty() {
            self.label = Some("Сохранённая группа".into());
        }
        Ok(())
    }

    pub(super) fn clear(&mut self) -> Result<(), String> {
        self.engine.require_work()?;
        settings::store(&self.dir, settings::ROOTS, &Vec::<String>::new())?;
        self.engine.clear_selection()?;
        self.roots.clear();
        self.label = None;
        self.sample = None;
        Ok(())
    }
    pub(super) fn choose(&mut self, group: Selection, persist: bool) -> Result<(), String> {
        self.engine.select_and_save(&group.members, || {
            if persist {
                settings::store(&self.dir, settings::ROOTS, &group.roots)
            } else {
                Ok(())
            }
        })?;
        self.roots = group.roots;
        self.label = Some(group.label);
        self.sample = None;
        Ok(())
    }
    pub(super) fn select_demo(&mut self) -> Result<(), String> {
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
        self.roots.clear();
        self.label = None;
        self.sample = Some(child);
        Ok(())
    }
}
