use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use serde::{Deserialize, Serialize};
use windows::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows::core::PCWSTR;

use super::{Priority, Target};

const FILE_NAME: &str = "recovery.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Phase {
    Prepared,
    Applied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Journal {
    pub(super) target: Target,
    pub(super) original: Priority,
    pub(super) requested: Priority,
    pub(super) phase: Phase,
}

impl Journal {
    pub(super) fn prepare(target: Target, original: Priority) -> Self {
        Self {
            target,
            original,
            requested: Priority::BelowNormal,
            phase: Phase::Prepared,
        }
    }

    fn valid(self) -> bool {
        self.target.pid != 0
            && self.target.creation != 0
            && self.original.can_lower()
            && self.requested == Priority::BelowNormal
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Document {
    Single {
        version: u8,
        target: Target,
        original: Priority,
        requested: Priority,
        phase: Phase,
    },
    Group {
        version: u8,
        entries: Vec<Journal>,
    },
}

pub(super) fn load(dir: &Path) -> Result<Vec<Journal>, String> {
    let bytes = match fs::read(dir.join(FILE_NAME)) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(format!("Не удалось прочитать {FILE_NAME}. {err}")),
    };
    let document: Document = serde_json::from_slice(&bytes)
        .map_err(|_| format!("Файл {FILE_NAME} повреждён. Приоритет не меняли."))?;
    let invalid = format!("Неизвестная версия или неверные данные в {FILE_NAME}.");
    let entries = match document {
        Document::Single {
            version: 1,
            target,
            original,
            requested,
            phase,
        } => {
            vec![Journal {
                target,
                original,
                requested,
                phase,
            }]
        }
        Document::Group {
            version: 2,
            entries,
        } => entries,
        _ => return Err(invalid),
    };
    let mut seen = HashSet::new();
    if entries.is_empty()
        || entries
            .iter()
            .any(|entry| !entry.valid() || !seen.insert(entry.target.pid))
    {
        return Err(invalid);
    }
    Ok(entries)
}

pub(super) fn save(dir: &Path, entries: &[Journal], replace: bool) -> Result<(), String> {
    if entries.is_empty() {
        return remove(dir);
    }
    let document = Document::Group {
        version: 2,
        entries: entries.to_vec(),
    };
    let error = |err| format!("Не удалось записать {FILE_NAME}. {err}");
    let bytes = serde_json::to_vec_pretty(&document)
        .map_err(|err| format!("Не удалось подготовить {FILE_NAME}. {err}"))?;
    fs::create_dir_all(dir).map_err(error)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = dir.join(format!(".recovery-{}-{stamp}.tmp", std::process::id()));
    let mut file = File::create_new(&temp).map_err(error)?;
    let written = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = written.map_err(error).and_then(|_| {
        let from = wide(&temp);
        let to = wide(&dir.join(FILE_NAME));
        let mut flags = MOVEFILE_WRITE_THROUGH;
        if replace {
            flags |= MOVEFILE_REPLACE_EXISTING;
        }
        // SAFETY: both null-terminated path buffers live through this synchronous same-directory move.
        unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), flags) }
            .map_err(|err| format!("Не удалось сохранить {FILE_NAME}. {err}"))
    });
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

pub(super) fn remove(dir: &Path) -> Result<(), String> {
    match fs::remove_file(dir.join(FILE_NAME)) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("Не удалось удалить {FILE_NAME}. {err}")),
    }
}
