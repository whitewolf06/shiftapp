use super::{
    Engine, Journal, Phase, Process, Restore, Target, journal, plan_restore, stale, unsupported,
};

impl Engine {
    pub fn game(&mut self) -> Result<(), String> {
        if !self.cleanup.is_empty() {
            return Err("Повторите «Работу», чтобы завершить восстановление.".into());
        }
        if self.selected.is_empty() {
            return Err("Сначала выберите процесс.".into());
        }
        let mut batch = Batch::new(self, self.selected.len());
        let mut changes = Vec::new();
        for &target in &self.selected {
            match batch.prepare(target) {
                Ok(Some(action)) => changes.push(action),
                Ok(None) => {}
                Err(err) => batch.errors.push(err),
            }
        }

        // One atomic write covers every prospective change. Keep the verified handles
        // alive across the write so a replacement process can never be modified.
        batch.publish(self)?;
        for (process, entry) in changes {
            if let Err(err) = batch.apply(process, entry) {
                batch.errors.push(err);
            }
        }
        batch.finish(self)
    }

    pub fn work(&mut self) -> Result<(), String> {
        self.work_with(open_target)
    }

    pub(super) fn work_with(
        &mut self,
        mut open: impl FnMut(Target) -> Result<Option<Process>, String>,
    ) -> Result<(), String> {
        let mut batch = Batch::new(self, self.pending.len());
        for &entry in &self.pending {
            if self.cleanup.contains(&entry.target) {
                batch.forget(entry.target);
            } else if let Err(err) = open(entry.target).and_then(|p| batch.restore(entry, p)) {
                batch.errors.push(err);
            }
        }
        batch.finish(self)
    }
}

struct Batch {
    total: usize,
    entries: Vec<Journal>,
    stale: Vec<Target>,
    errors: Vec<String>,
}

impl Batch {
    fn new(engine: &Engine, total: usize) -> Self {
        Self {
            total,
            entries: engine.pending.clone(),
            stale: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn prepare(&mut self, target: Target) -> Result<Option<(Process, Journal)>, String> {
        let Some(process) = open_target(target)? else {
            return Err(self.skip_stale(target));
        };
        let current = process.priority()?;
        if let Some(entry) = self.entries.iter_mut().find(|e| e.target == target) {
            if current == entry.requested {
                entry.phase = Phase::Applied;
                return Ok(None);
            }
            // Only retry a previously unconfirmed write if the original is still in place.
            if entry.phase == Phase::Prepared && current == entry.original {
                return Ok(Some((process, *entry)));
            }
            return Err(self.skip_changed(target));
        }
        if !current.can_lower() {
            return Err(unsupported(target.pid));
        }
        let entry = Journal::prepare(target, current);
        self.entries.push(entry);
        Ok(Some((process, entry)))
    }

    fn apply(&mut self, process: Process, entry: Journal) -> Result<(), String> {
        if process.priority()? != entry.original {
            return Err(self.skip_changed(entry.target));
        }
        process.set_and_verify(entry.requested)?;
        if let Some(saved) = self.entries.iter_mut().find(|e| e.target == entry.target) {
            saved.phase = Phase::Applied;
        }
        Ok(())
    }

    fn restore(&mut self, entry: Journal, process: Option<Process>) -> Result<(), String> {
        let Some(process) = process else {
            return Err(self.skip_stale(entry.target));
        };
        let current = process.priority()?;
        match plan_restore(entry, Some((process.target, current))) {
            Restore::Stale => return Err(self.skip_stale(entry.target)),
            Restore::ExternalChange => return Err(self.skip_changed(entry.target)),
            Restore::Unchanged => {}
            Restore::Set(original) => process.set_and_verify(original)?,
        }
        self.forget(entry.target);
        Ok(())
    }

    fn forget(&mut self, target: Target) {
        self.entries.retain(|entry| entry.target != target);
    }

    fn skip_stale(&mut self, target: Target) -> String {
        self.forget(target);
        self.stale.push(target);
        stale(target.pid)
    }

    fn skip_changed(&mut self, target: Target) -> String {
        self.forget(target);
        format!(
            "Приоритет процесса с PID {} уже изменился. Оставили его как есть.",
            target.pid
        )
    }

    fn publish(&mut self, engine: &mut Engine) -> Result<(), String> {
        if self.entries != engine.pending {
            journal::save(&engine.dir, &self.entries, engine.active())?;
            engine.pending.clone_from(&self.entries);
        }
        engine
            .selected
            .retain(|target| !self.stale.contains(target));
        engine.cleanup.clear();
        self.stale.clear();
        Ok(())
    }

    fn finish(mut self, engine: &mut Engine) -> Result<(), String> {
        let successful = self.total - self.errors.len();
        if let Err(error) = self.publish(engine) {
            engine.cleanup = engine
                .pending
                .iter()
                .filter(|entry| {
                    !self
                        .entries
                        .iter()
                        .any(|saved| saved.target == entry.target)
                })
                .map(|entry| entry.target)
                .collect();
            engine
                .selected
                .retain(|target| !self.stale.contains(target));
            self.errors
                .push(format!("{error} Повторите восстановление через «Работу»."));
        }
        if self.errors.is_empty() {
            return Ok(());
        }
        let details = self.errors.join("\n");
        if self.total <= 1 {
            return Err(details);
        }
        Err(format!(
            "Процессов без ошибок {} из {}. Осталось в журнале {}.\n{details}",
            successful,
            self.total,
            engine.pending_count(),
        ))
    }
}

fn open_target(target: Target) -> Result<Option<Process>, String> {
    if target.pid == std::process::id() {
        // The OS may have recycled a PID from a previous session for this instance.
        return Ok(None);
    }
    Ok(Process::open(target.pid, true)?.filter(|process| process.target == target))
}
