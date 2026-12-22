use super::{JOURNAL, Key, Manager, PathBuf, label, settings};
use crate::targets::apps::Original;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    pub key: Key,
    pub path: PathBuf,
    pub original: Original,
}

impl Manager {
    pub fn work(&mut self) -> Result<(), String> {
        self.due = None;
        self.paused = false;
        self.seen.clear();
        if self.recovering {
            let entries = settings::load::<Vec<Entry>>(&self.dir, JOURNAL)?;
            let mut unique = std::collections::BTreeSet::new();
            if entries.iter().any(|e| {
                e.key.0 == 0
                    || e.key.1 == 0
                    || !self.scope.accepts(&e.path)
                    || !unique.insert(e.key)
            }) {
                return Err("Неверная запись в журнале восстановления приложений.".into());
            }
            self.pending = entries;
            self.recovering = false;
        }
        if !self.pending.is_empty() {
            let alive = self.scan.keys(|_| true)?;
            let mut keep = Vec::new();
            for entry in &self.pending {
                let target = format!("{} · {}", label(&entry.path), entry.key.0);
                let result = if !alive.contains(&entry.key) {
                    Ok("Процесс уже завершён")
                } else if let Some(h) = self.scan.open(entry.key, true) {
                    if h.path == entry.path {
                        h.restore(entry.original)
                    } else {
                        Err("Путь не совпал. Процесс не изменён")
                    }
                } else {
                    Err("Не удалось проверить процесс")
                };
                self.report.add(target, result);
                if result.is_err() {
                    keep.push(entry.clone())
                } else {
                    self.confirmed.remove(&entry.key);
                }
            }
            self.pending = keep;
            self.dirty = true;
        }
        if self.dirty {
            // Forget completed entries in memory even if the disk is temporarily locked.
            settings::store(&self.dir, JOURNAL, &self.pending)?;
            self.dirty = false;
        }
        if !self.pending.is_empty() {
            return Err("Часть приложений не восстановлена. Повтори переход в «Работу».".into());
        }
        self.scan = Default::default();
        Ok(())
    }
}
