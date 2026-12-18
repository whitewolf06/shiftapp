//! Read a single development-process snapshot when requested, outside the message loop.
mod cwd;
pub(crate) mod games;
mod identity;
mod metrics;
pub(crate) mod monitor;
mod task;
pub(crate) use metrics::processors;

use std::{collections::HashSet, mem::size_of, path::PathBuf, thread, time::Duration};
use windows::{
    Win32::{
        Foundation::{ERROR_NO_MORE_FILES, HANDLE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
    },
    core::Owned,
};

const SAMPLE_INTERVAL: Duration = Duration::from_millis(350);

#[derive(Debug, Clone, serde::Serialize)]
pub struct Candidate {
    pub pid: u32,
    pub creation: u64,
    pub name: String,
    pub parent_pid: u32,
    pub cpu_percent: Option<f64>,
    pub working_set: Option<u64>,
    pub private_bytes: Option<u64>,
    pub eligible: bool,
    #[serde(skip)]
    pub cwd: Option<PathBuf>,
}

struct Process {
    pid: u32,
    parent_pid: u32,
    name: String,
    handle: Owned<HANDLE>,
}

pub(crate) fn diagnostic_project(pid: u32, creation: u64, name: &str) -> Option<String> {
    if !task::candidate(&name.to_ascii_lowercase()) {
        return None;
    }
    let owner = identity::current().ok()?;
    let handle = identity::verified(pid, name, &owner, &mut vec![0; 32768])?;
    if metrics::Sample::read(&handle)?.creation != creation {
        return None;
    }
    let root = crate::projects::project_root(&cwd::read(pid, creation)?)?;
    let title = root.file_name()?.to_str()?;
    let build = cwd::task(pid, creation, &name.to_ascii_lowercase()).unwrap_or(false);
    (title.len() <= 80
        && title
            .chars()
            .all(|c| c.is_alphanumeric() || " -._".contains(c)))
    .then(|| {
        if build {
            format!("{title} · сборка или тест")
        } else {
            title.to_string()
        }
    })
}

fn allowed(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "node.exe" | "esbuild.exe" | "vite.exe" | "cargo.exe" | "rustc.exe"
    ) || (lower.starts_with("seefactory-editor") && lower.ends_with(".exe"))
}

fn take_name(entry: &PROCESSENTRY32W, seen: &mut HashSet<u32>) -> Option<String> {
    let end = entry
        .szExeFile
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(entry.szExeFile.len());
    let name = String::from_utf16(&entry.szExeFile[..end]).ok()?;
    (allowed(&name) && seen.insert(entry.th32ProcessID)).then_some(name)
}

fn enumerate() -> Result<Vec<Process>, String> {
    let owner = identity::current()?;
    let mut seen = HashSet::new();
    // SAFETY: the snapshot handle is owned once, only after a successful API call.
    let snapshot = unsafe {
        Owned::new(
            CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
                .map_err(|e| format!("Не удалось получить список процессов. {e}"))?,
        )
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut candidates = Vec::new();
    let mut path = vec![0u16; 32768];
    // SAFETY: the snapshot remains open and dwSize describes the whole writable entry.
    let mut result = unsafe { Process32FirstW(*snapshot, &mut entry) };
    while result.is_ok() {
        let pid = entry.th32ProcessID;
        if let Some(name) = take_name(&entry, &mut seen)
            && let Some(handle) = identity::verified(pid, &name, &owner, &mut path)
            && metrics::eligible(&handle).is_some()
        {
            candidates.push(Process {
                pid,
                parent_pid: entry.th32ParentProcessID,
                name,
                handle,
            });
        }
        // SAFETY: same snapshot and entry buffer as Process32FirstW. No field is borrowed.
        result = unsafe { Process32NextW(*snapshot, &mut entry) };
    }
    if let Err(error) = result
        && error.code() != ERROR_NO_MORE_FILES.to_hresult()
    {
        return Err(format!("Не удалось дочитать список процессов. {error}"));
    }
    Ok(candidates)
}

pub fn list() -> Result<Vec<Candidate>, String> {
    inventory(true)
}

pub(crate) fn inventory(measure: bool) -> Result<Vec<Candidate>, String> {
    let processors = metrics::processors();
    let started: Vec<_> = enumerate()?
        .into_iter()
        .filter_map(|process| {
            let first = metrics::Sample::read(&process.handle)?;
            Some((process, first))
        })
        .collect();
    if started.is_empty() {
        return Ok(Vec::new());
    }
    // Hold each handle across the shared interval to avoid sampling a replacement PID.
    if measure {
        thread::sleep(SAMPLE_INTERVAL);
    }
    // Finish all CPU measurements before slower metadata reads can skew the window.
    let measured: Vec<_> = started
        .into_iter()
        .map(|(process, first)| {
            let cpu_percent = measure
                .then(|| metrics::Sample::read(&process.handle))
                .flatten()
                .and_then(|end| first.percent(&end, processors));
            (process, first.creation, cpu_percent)
        })
        .collect();

    let mut candidates = Vec::with_capacity(measured.len());
    for (process, creation, cpu_percent) in measured {
        let Process {
            pid,
            parent_pid,
            name,
            handle,
        } = process;
        if !identity::alive(&handle) {
            continue;
        }
        let Some(eligible) = metrics::eligible(&handle) else {
            continue;
        };
        let (working_set, private_bytes) = if measure {
            metrics::memory(&handle)
        } else {
            (None, None)
        };
        let cwd = cwd::read(pid, creation);
        if identity::alive(&handle) {
            candidates.push(Candidate {
                pid,
                creation,
                name,
                parent_pid,
                cpu_percent,
                working_set,
                private_bytes,
                eligible,
                cwd,
            });
        }
    }
    candidates.sort_by_cached_key(|item| (item.name.to_ascii_lowercase(), item.pid));
    Ok(candidates)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_live_metrics_without_accessing_the_working_directory() {
        let owner = identity::current().unwrap();
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_str().unwrap();
        let pid = std::process::id();
        let handle = identity::verified(pid, name, &owner, &mut vec![0; 32768]).unwrap();
        let first = metrics::Sample::read(&handle).unwrap();
        let (working_set, private_bytes) = metrics::memory(&handle);
        assert!(working_set.unwrap() > 0);
        assert!(private_bytes.unwrap() > 0);
        let second = metrics::Sample::read(&handle).unwrap();
        assert!(first.creation > 0);
        assert_eq!(first.creation, second.creation);
        let cpu = first.percent(&second, metrics::processors()).unwrap();
        assert!((0.0..=100.0).contains(&cpu));
    }

    #[test]
    fn keeps_same_name_processes_distinct_and_suppresses_duplicate_pids() {
        let mut seen = HashSet::new();
        let mut entry = PROCESSENTRY32W {
            th32ProcessID: 42,
            ..Default::default()
        };
        for (output, unit) in entry.szExeFile.iter_mut().zip("node.exe".encode_utf16()) {
            *output = unit;
        }
        assert_eq!(take_name(&entry, &mut seen).as_deref(), Some("node.exe"));
        assert_eq!(take_name(&entry, &mut seen), None);
        entry.th32ProcessID += 1;
        assert_eq!(take_name(&entry, &mut seen).as_deref(), Some("node.exe"));
    }

    #[test]
    fn serialization_excludes_the_working_directory_and_keeps_unknown_values() {
        let candidate = Candidate {
            pid: 123,
            creation: 42,
            name: "node.exe".into(),
            parent_pid: 45,
            cpu_percent: None,
            working_set: Some(1500),
            private_bytes: None,
            eligible: false,
            cwd: Some(PathBuf::from("private")),
        };
        let json = serde_json::to_value(&candidate).unwrap();
        assert!(json.get("cwd").is_none());
        assert!(json["cpu_percent"].is_null());
        assert!(json["private_bytes"].is_null());
        assert_eq!(json["working_set"], 1500);
        assert_eq!(json["eligible"], false);
    }

    #[test]
    fn matches_exact_developer_names_and_editor_variants_only() {
        for name in [
            "NODE.EXE",
            "esbuild.exe",
            "Vite.exe",
            "cargo.exe",
            "rustc.exe",
            "SeeFactory-Editor.exe",
            "SeeFactory-Editor-v31.exe",
        ] {
            assert!(allowed(name), "{name}");
        }
        for name in [
            "node.exe.bak",
            "node-helper.exe",
            "SeeFactory.exe",
            "other-SeeFactory-Editor.exe",
            "SeeFactory-Editor.cmd",
            "shift-core.exe",
        ] {
            assert!(!allowed(name), "{name}");
        }
    }
}
