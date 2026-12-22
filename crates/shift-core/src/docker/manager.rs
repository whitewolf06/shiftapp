use super::{Backend, Container, Entry, Status, api::Desktop, journal};
use std::{
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const BATCH: usize = 4;
const ENTER_BUDGET: Duration = Duration::from_secs(6);

pub(crate) struct Manager {
    pub report: shift_core::profile::Report,
    pub(super) backend: Box<dyn Backend + Send>,
    root: PathBuf,
    selected: Vec<Entry>,
    pending: Vec<Entry>,
    pub(super) isolated: bool,
}

impl Manager {
    pub fn new(root: &Path, isolated: bool) -> Self {
        Self {
            report: Default::default(),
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
            changes: self.pending.clone(),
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
        self.choose_and_save(items, |_| Ok(()))
    }

    pub fn choose_and_save(
        &mut self,
        items: Vec<Entry>,
        save: impl FnOnce(&[Entry]) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.active() {
            return Err("Сначала верни режим «Работа».".into());
        }
        if !items.is_empty() && self.isolated {
            return Err("Изолированная копия не управляет Docker.".into());
        }
        save(&items)?;
        self.selected = items;
        Ok(())
    }

    pub fn game(&mut self) -> Result<(), String> {
        self.game_plan(&self.selected.clone(), Instant::now())
    }

    pub(super) fn game_plan(&mut self, plan: &[Entry], start: Instant) -> Result<(), String> {
        if plan.is_empty() || self.active() {
            return Ok(());
        }
        for item in plan {
            self.report.add(
                item.original.name.clone(),
                Err("Ограничение не подтверждено"),
            );
        }
        if self.isolated || !journal::load(&self.root)?.is_empty() {
            return Err("Восстанови Docker через «Работу».".into());
        }
        let deadline = start + ENTER_BUDGET;
        let list = self.fetch(plan)?;
        for item in plan {
            item.validate()?;
            if !list
                .iter()
                .any(|c| item.eligible(c) && c.name == item.original.name)
            {
                return Err(format!(
                    "Контейнер {} изменился. Обнови список Docker.",
                    item.original.name
                ));
            }
        }
        if let Err(reason) = self.enter(plan, deadline) {
            if !self.active() {
                return Err(reason);
            }
            return Err(match self.work() {
                Ok(()) => reason,
                Err(e) => format!("{reason} {e}"),
            });
        }
        self.report.clear();
        for item in plan {
            let message = match item.choice.mode {
                super::Mode::Pause => "Пауза подтверждена".to_owned(),
                super::Mode::Cpu => format!(
                    "Лимит подтверждён · {} CPU",
                    f64::from(item.choice.milli) / 1000.0
                ),
            };
            self.report.add(item.original.name.clone(), Ok(&message));
        }
        Ok(())
    }

    fn enter(&mut self, plan: &[Entry], deadline: Instant) -> Result<(), String> {
        for batch in plan.chunks(BATCH) {
            if Instant::now() >= deadline {
                return Err("Docker долго отвечает. Обнови список.".into());
            }
            // Publish only batches that may have reached Docker. A later failed
            // write leaves both the disk and in-memory plans at the prior prefix.
            let end = self.pending.len() + batch.len();
            journal::save(&self.root, &plan[..end])?;
            self.pending.extend_from_slice(batch);
            let backend = &*self.backend;
            for result in parallel(batch, |entry| {
                backend.apply(&entry.choice.id, entry.requested())
            }) {
                result?;
            }
        }
        let now = self.fetch(&self.pending)?;
        for entry in &self.pending {
            if !now.iter().any(|c| entry.applied(c)) {
                return Err(format!(
                    "Docker не подтвердил изменение {}.",
                    entry.original.name
                ));
            }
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
        let mut changed = false;
        let mut left = vec![];
        let mut failure = None;
        let backend = &*self.backend;
        for batch in self.pending.chunks(BATCH) {
            // A failed inspect for one ID must not strand its neighbours.
            let results = parallel(batch, |entry| restore(backend, entry));
            for (entry, result) in batch.iter().zip(results) {
                self.report.add(
                    entry.original.name.clone(),
                    match &result {
                        Ok(Restored::Done) => Ok("Настройки восстановлены или контейнер удалён"),
                        Ok(Restored::External) => Err("Внешнее изменение сохранено"),
                        Err(e) => Err(e),
                    },
                );
                match result {
                    Ok(Restored::Done) => {}
                    Ok(Restored::External) => changed = true,
                    Err(reason) => {
                        left.push(entry.clone());
                        failure.get_or_insert(reason);
                    }
                }
            }
        }
        journal::save(&self.root, &left)?;
        self.pending = left;
        if let Some(reason) = failure {
            return Err(reason);
        }
        if changed {
            return Err("Часть настроек Docker изменена извне. Оставили их как есть.".into());
        }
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
}

enum Restored {
    Done,
    External,
}

fn restore(backend: &dyn Backend, entry: &Entry) -> Result<Restored, String> {
    let id = &entry.choice.id;
    let inspect = || {
        backend
            .inspect(std::slice::from_ref(id))
            .map(|mut rows| rows.pop())
    };
    let Some(mut now) = inspect()? else {
        return Ok(Restored::Done);
    };
    if let Some(command) = entry.restore(&now) {
        // Even after a transport error Docker may already have applied the change.
        let outcome = backend.apply(id, command);
        let Some(current) = inspect()? else {
            return Ok(Restored::Done);
        };
        now = current;
        if entry.restore(&now).is_some() {
            outcome?;
            return Err("Docker не подтвердил возврат. Повтори «Работу».".into());
        }
    }
    Ok(if entry.restored(&now) {
        Restored::Done
    } else {
        Restored::External
    })
}

fn parallel<T: Send>(
    batch: &[Entry],
    run: impl Fn(&Entry) -> Result<T, String> + Sync,
) -> Vec<Result<T, String>> {
    thread::scope(|scope| {
        let mut jobs = Vec::new();
        for entry in batch {
            jobs.push(thread::Builder::new().spawn_scoped(scope, || run(entry)));
        }
        jobs.into_iter()
            .zip(batch)
            .map(|(job, entry)| {
                job.map_err(|e| e.to_string())
                    .and_then(|j| j.join().map_err(|_| "Прерван запрос Docker.".to_string())?)
                    .map_err(|e| format!("{}. {e}", entry.original.name))
            })
            .collect()
    })
}
