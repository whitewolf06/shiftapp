use super::*;

impl Budget {
    pub fn priority_rows(&self) -> Vec<Value> {
        // Stable sort keeps FIFO for live jobs. A later request may be cancelled first.
        let mut rows: Vec<_> = self.priority.iter().collect();
        rows.sort_by_key(|row| row.finished.map(std::cmp::Reverse));
        rows.into_iter()
            .map(|row| {
                let task = &row.task;
                let (managed, limited) = if row.phase == Phase::Running {
                    self.entries.iter().find(|e| e.owner == row.owner)
                        .map(Entry::activity).unwrap_or_default()
                } else {
                    (false, false)
                };
                json!({
                    "id":row.id, "project":task.project, "job":task.job, "operation":task.operation,
                    "phase":row.phase, "reason":row.reason, "requested_at_ms":row.requested_at_ms,
                    "workers":task.workers, "ram_mib":task.ram_mib, "managed":managed, "limited":limited,
                })
            })
            .collect()
    }

    /// Wake the tray with a nonblocking message. No UI work under the budget lock.
    pub fn on_queue_result(&mut self, wake: impl Fn() + Send + 'static) {
        self.queue_wake = Some(Box::new(wake));
    }

    pub fn take_queue_result(&mut self) -> Option<String> {
        let row = self
            .priority
            .iter_mut()
            .filter(|row| row.notice)
            .min_by_key(|row| row.finished)?;
        row.notice = false;
        let task = &row.task;
        let kind = if task.operation == Operation::Test {
            "Тесты"
        } else {
            "Сборка"
        };
        let result = match (row.phase, row.reason) {
            (Phase::Done, _) => "Успешно",
            (Phase::Cancelled, _) => "Отменено до запуска",
            (Phase::Expired, _) => "Время ожидания истекло",
            (_, "runner_gone") => "Связь с процессом запуска потеряна",
            (_, "command_failed") => "Ошибка выполнения",
            _ => "Не удалось запустить",
        };
        Some(format!(
            "{kind} · {} · {}\n{result}",
            task.project, task.job
        ))
    }
}
