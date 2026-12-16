use super::{Backend, Change, Container, Entry, Status, api::Desktop, journal};
use std::{
    path::{Path, PathBuf},
    thread,
};

pub(crate) struct Manager {
    pub(super) backend: Box<dyn Backend + Send>,
    root: PathBuf,
    selected: Vec<Entry>,
    pending: Vec<Entry>,
    isolated: bool,
}

impl Manager {
    pub fn new(root: &Path, isolated: bool) -> Self {
        Self {
            backend: Box::new(Desktop),
            root: root.into(),
            selected: vec![],
            pending: vec![],
            isolated,
        }
    }

    pub fn status(&self) -> Status {
        Status {
            items: self.selected.iter().map(|e| e.choice.clone()).collect(),
            pending: self.pending.len(),
        }
    }

    pub fn selected(&self) -> bool {
        !self.selected.is_empty()
    }
    pub fn active(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn recovered(&self) -> bool {
        !self.active() && (self.isolated || journal::load(&self.root).is_ok_and(|v| v.is_empty()))
    }

    pub fn choose(&mut self, items: Vec<Entry>) -> Result<(), String> {
        if self.active() {
            return Err("Сначала верни режим «Работа».".into());
        }
        if !items.is_empty() && self.isolated {
            return Err("Изолированная копия не управляет Docker.".into());
        }
        self.selected = items;
        Ok(())
    }

    pub fn game(&mut self) -> Result<(), String> {
        if !self.selected() || self.active() {
            return Ok(());
        }
        if self.isolated || !journal::load(&self.root)?.is_empty() {
            return Err("Восстанови Docker через «Работу».".into());
        }
        let list = self.fetch(&self.selected)?;
        for item in &self.selected {
            item.validate()?;
            if !list.iter().any(|c| item.eligible(c)) {
                return Err(format!(
                    "Контейнер {} изменился. Обнови список Docker.",
                    item.original.name
                ));
            }
        }
        journal::save(&self.root, &self.selected)?;
        self.pending = self.selected.clone();
        let commands = self
            .pending
            .iter()
            .map(|entry| (entry, entry.requested()))
            .collect::<Vec<_>>();
        let failure = self.apply(&commands);
        let result = self.fetch(&self.pending).and_then(|now| {
            for entry in &self.pending {
                if !now.iter().any(|c| entry.applied(c)) {
                    return Err(format!(
                        "Docker не подтвердил изменение {}.",
                        entry.original.name
                    ));
                }
            }
            Ok(())
        });
        if let Some(reason) = failure.or_else(|| result.err()) {
            return Err(match self.work() {
                Ok(()) => reason,
                Err(e) => format!("{reason} {e}"),
            });
        }
        Ok(())
    }

    pub fn work(&mut self) -> Result<(), String> {
        if self.isolated {
            return Ok(());
        }
        if !self.active() {
            self.pending = journal::load(&self.root)?;
            if !self.active() {
                return Ok(());
            }
        }
        let list = self.fetch(&self.pending)?;
        let mut changed = false;
        let mut commands = Vec::new();
        for entry in &self.pending {
            if let Some(now) = list.iter().find(|c| c.id == entry.original.id) {
                if let Some(cmd) = entry.restore(now) {
                    commands.push((entry, cmd));
                } else if !entry.restored(now) {
                    changed = true;
                }
            }
        }
        let mut left = vec![];
        if !commands.is_empty() {
            let cause = self.apply(&commands);
            let current = self.fetch(&self.pending)?;
            for (entry, _) in commands {
                if let Some(now) = current.iter().find(|c| c.id == entry.original.id)
                    && !entry.restored(now)
                {
                    if entry.restore(now).is_some() {
                        left.push(entry.clone());
                    } else {
                        changed = true;
                    }
                }
            }
            if !left.is_empty() {
                self.publish(left)?;
                return Err(cause
                    .unwrap_or_else(|| "Docker не подтвердил возврат. Повтори «Работу».".into()));
            }
        }
        self.publish(left)?;
        if changed {
            return Err("Часть настроек Docker изменена извне. Оставили их как есть.".into());
        }
        Ok(())
    }

    fn publish(&mut self, entries: Vec<Entry>) -> Result<(), String> {
        journal::save(&self.root, &entries)?;
        self.pending = entries;
        Ok(())
    }

    fn fetch(&self, entries: &[Entry]) -> Result<Vec<Container>, String> {
        self.backend.inspect(
            &entries
                .iter()
                .map(|e| e.choice.id.clone())
                .collect::<Vec<_>>(),
        )
    }

    fn apply(&self, calls: &[(&Entry, Change)]) -> Option<String> {
        // Keep a bounded number of Docker clients and check every result against
        // a fresh inspection. Stop applying new restrictions after a failed wave.
        let backend = &*self.backend;
        let mut failure = None;
        for group in calls.chunks(4) {
            thread::scope(|scope| {
                let mut jobs = Vec::new();
                for (entry, command) in group {
                    let id = &entry.choice.id;
                    match thread::Builder::new()
                        .spawn_scoped(scope, move || backend.apply(id, *command))
                    {
                        Ok(handle) => jobs.push((handle, &entry.original.name)),
                        Err(e) => failure = Some(e.to_string()),
                    }
                }
                for (job, name) in jobs {
                    if let Err(e) = job
                        .join()
                        .unwrap_or_else(|_| Err("Прерван запрос Docker.".into()))
                    {
                        failure = Some(format!("{name}. {e}"));
                    }
                }
            });
            if failure.is_some() && group.iter().any(|(e, c)| e.requested() == *c) {
                break;
            }
        }
        failure
    }
}
