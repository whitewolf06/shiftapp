use super::{Change, Container, Entry, Mode};

impl Container {
    fn quota(&self) -> i64 {
        if self.quota == 0 { -1 } else { self.quota }
    }
    pub(super) fn same_limits(&self, other: &Self) -> bool {
        self.nano == other.nano && self.period == other.period && self.quota() == other.quota()
    }
    fn same_run(&self, other: &Self) -> bool {
        self.id == other.id && self.started == other.started && self.running && other.running
    }
}

impl Entry {
    pub(super) fn validate(&self) -> Result<(), String> {
        let c = &self.original;
        let choice = &self.choice;
        let valid = c.id.len() == 64
            && c.id
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'));
        if !valid
            || c.id != choice.id
            || c.started.is_empty()
            || c.started != choice.started
            || !c.running
            || c.paused
        {
            return Err("Контейнер изменился или уже на паузе. Обнови список Docker.".into());
        }
        if choice.mode == Mode::Pause {
            return if choice.milli == 0 {
                Ok(())
            } else {
                Err("Для паузы лимит CPU не нужен.".into())
            };
        }
        if !(100..=16000).contains(&choice.milli)
            || c.nano < 0
            || c.quota < -1
            || (c.period != 0 && !(1000..=1_000_000).contains(&c.period))
            || (c.nano > 0 && (c.period != 0 || c.quota > 0))
            || (c.quota > 0 && c.quota < 1000)
        {
            return Err(
                "Проверь настройки CPU контейнера. Для нестандартной квоты доступна пауза.".into(),
            );
        }
        match self.requested() {
            Change::Nano(value) if value >= c.nano => Err("Выбери лимит ниже текущего.".into()),
            Change::Quota { quota, .. } if quota < 1000 || c.quota > 0 && quota >= c.quota => {
                Err("Проверь лимит CPU. Нужна квота от 1000 мкс и ниже текущей.".into())
            }
            _ => Ok(()),
        }
    }

    pub(super) fn eligible(&self, now: &Container) -> bool {
        self.original.same_run(now)
            && !now.paused
            && (self.choice.mode == Mode::Pause || self.original.same_limits(now))
    }

    pub(super) fn requested(&self) -> Change {
        let c = &self.original;
        let milli = i64::from(self.choice.milli);
        if self.choice.mode == Mode::Pause {
            Change::Pause
        } else if c.nano > 0 {
            Change::Nano(milli * 1_000_000)
        } else {
            let period = if c.period > 0 { c.period } else { 100_000 };
            Change::Quota {
                quota: period * milli / 1000,
                period: c.period,
            }
        }
    }

    pub(super) fn applied(&self, now: &Container) -> bool {
        self.original.same_run(now) && self.restore(now).is_some()
    }

    // Pause belongs to a single run. CPU configuration, unlike pause, persists
    // across restarts of the same container ID. Never address a name or new ID.
    pub(super) fn restore(&self, now: &Container) -> Option<Change> {
        let old = &self.original;
        if now.id != old.id {
            return None;
        }
        match self.requested() {
            Change::Pause if now.paused && old.same_run(now) => Some(Change::Resume),
            Change::Nano(n)
                if now.nano == n && old.period == now.period && old.quota() == now.quota() =>
            {
                Some(Change::Nano(old.nano))
            }
            Change::Quota { quota, period }
                if now.nano == 0 && now.quota == quota && now.period == period =>
            {
                // Docker ignores updates with zero quota. -1 restores the unlimited
                // policy when inspect originally reported an unspecified value (0).
                Some(Change::Quota {
                    quota: old.quota(),
                    period,
                })
            }
            _ => None,
        }
    }

    pub(super) fn restored(&self, now: &Container) -> bool {
        if self.choice.mode == Mode::Cpu {
            self.original.same_limits(now)
        } else {
            !self.original.same_run(now) || !now.paused
        }
    }
}
