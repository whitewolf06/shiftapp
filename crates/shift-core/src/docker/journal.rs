//! Persist the entire recovery plan before contacting Docker. The core holds
//! the instance lock; only its profile worker may replace this file.
use super::Entry;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    os::windows::fs::MetadataExt,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

const FILE: &str = "docker-recovery.json";
const MAX_BYTES: u64 = 256 * 1024;
const VERSION: u8 = 1;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    version: u8,
    entries: Vec<Entry>,
}

fn validate(entries: &[Entry]) -> Result<(), String> {
    if !(1..=64).contains(&entries.len()) {
        return Err(format!("В {FILE} должно быть от 1 до 64 контейнеров."));
    }
    let mut seen = HashSet::new();
    for entry in entries {
        entry.validate()?;
        if !seen.insert(&entry.original.id) {
            return Err(format!("Один контейнер указан дважды в {FILE}."));
        }
    }
    Ok(())
}

fn exists(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 => {
            Ok(true)
        }
        Ok(_) => Err(format!(
            "Для {FILE} нужен обычный файл без перенаправления."
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("Не удалось проверить {FILE}. {e}")),
    }
}

pub(super) fn load(root: &Path) -> Result<Vec<Entry>, String> {
    let path = root.join(FILE);
    if !exists(&path)? {
        return Ok(Vec::new());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("Не удалось прочитать {FILE}. {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("Файл {FILE} слишком большой."));
    }
    let journal: Journal = serde_json::from_slice(&bytes)
        .map_err(|_| format!("Неверный формат {FILE}. Проверь журнал восстановления Docker."))?;
    if journal.version != VERSION {
        return Err(format!("Неизвестная версия {FILE}."));
    }
    validate(&journal.entries)?;
    Ok(journal.entries)
}

pub(super) fn save(root: &Path, entries: &[Entry]) -> Result<(), String> {
    let path = root.join(FILE);
    let present = exists(&path)?;
    if entries.is_empty() {
        if present {
            fs::remove_file(path).map_err(|e| format!("Не удалось удалить {FILE}. {e}"))?;
        }
        return Ok(());
    }

    validate(entries)?;
    let journal = Journal {
        version: VERSION,
        entries: entries.to_vec(),
    };
    let bytes =
        serde_json::to_vec(&journal).map_err(|e| format!("Не удалось подготовить {FILE}. {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("Для {FILE} слишком много данных."));
    }

    let error = |e| format!("Не удалось записать {FILE}. {e}");
    fs::create_dir_all(root).map_err(error)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = root.join(format!(
        ".docker-recovery-{}-{stamp}.tmp",
        std::process::id()
    ));
    let mut file = File::create_new(&temp).map_err(error)?;
    let written = file.write_all(&bytes).and_then(|()| file.sync_all());
    drop(file);
    // Both names are in the same directory. Never truncate or unlink the
    // previous recovery plan while publishing the replacement.
    if let Err(e) = written.and_then(|()| fs::rename(&temp, path)) {
        let _ = fs::remove_file(temp);
        return Err(error(e));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
