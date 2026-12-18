//! Project identity is a canonical local directory, never a process or folder name.
use crate::targets::{self, Candidate};
mod selection;
pub use selection::Selection;
use std::{
    collections::{BTreeMap, HashMap},
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf, Prefix},
};
use windows::{
    Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, GetDriveTypeW},
    core::HSTRING,
};

#[derive(Debug, serde::Serialize)]
pub struct Project {
    pub root: Option<PathBuf>,
    pub name: String,
    pub cpu_percent: Option<f64>,
    pub working_set: Option<u64>,
    pub private_bytes: Option<u64>,
    pub members: Vec<Candidate>,
}

pub(crate) fn on_local_drive(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let (Prefix::Disk(drive) | Prefix::VerbatimDisk(drive)) = prefix.kind() else {
        return false;
    };
    let root = HSTRING::from(format!("{}:\\", char::from(drive)));
    // SAFETY: the drive root is a terminated string live for this call.
    let kind = unsafe { GetDriveTypeW(&root) };
    matches!(kind, 2 | 3 | 6) // Removable, fixed or RAM disk. Skip network mounts.
}

fn canonical(path: &Path) -> Option<PathBuf> {
    // Reject redirected components before resolving a local path. A junction
    // can otherwise turn an apparently local lookup into a network request.
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component);
        if matches!(component, Component::Normal(_)) {
            let meta = current.symlink_metadata().ok()?;
            if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                return None;
            }
        }
    }
    let dir = path.canonicalize().ok()?;
    if !on_local_drive(&dir) {
        return None;
    }
    let raw = dir.to_str()?;
    Some(PathBuf::from(raw.strip_prefix(r"\\?\").unwrap_or(raw)))
}

pub(crate) fn project_root(cwd: &Path) -> Option<PathBuf> {
    if !cwd.is_absolute() || !on_local_drive(cwd) {
        return None;
    }
    let dir = canonical(cwd)?;
    let mut fallback = None;
    let mut workspace = None;
    for folder in dir.ancestors().take_while(|p| p.parent().is_some()) {
        if folder
            .components()
            .any(|part| part.as_os_str().eq_ignore_ascii_case("node_modules"))
        {
            continue;
        }
        // A Git worktree uses a .git file. The nearest Git boundary wins over
        // package manifests, including nested packages in a monorepo.
        match folder.join(".git").symlink_metadata() {
            Ok(_) => return Some(folder.to_owned()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return None,
        }
        let manifest = |name: &str| {
            folder
                .join(name)
                .symlink_metadata()
                .is_ok_and(|meta| meta.is_file())
        };
        if workspace.is_none() && manifest("pnpm-workspace.yaml") {
            workspace = Some(folder.to_owned());
        }
        if fallback.is_none()
            && [
                "package.json",
                "Cargo.toml",
                "pyproject.toml",
                "go.mod",
                "composer.json",
            ]
            .iter()
            .any(|name| manifest(name))
        {
            fallback = Some(folder.to_owned());
        }
    }
    workspace.or(fallback)
}

pub fn snapshot() -> Result<Vec<Project>, String> {
    Ok(group(targets::list()?))
}

pub(crate) fn saved_members(
    roots: &std::collections::BTreeSet<PathBuf>,
) -> Result<Vec<(u32, u64)>, String> {
    if roots.is_empty() {
        return Ok(Vec::new());
    }
    let groups = group(targets::inventory(false)?);
    Ok(groups
        .iter()
        .filter(|p| p.root.as_ref().is_some_and(|r| roots.contains(r)))
        .flat_map(Project::eligible)
        .collect())
}

fn group(candidates: Vec<Candidate>) -> Vec<Project> {
    let mut cache = HashMap::new();
    let mut groups = BTreeMap::<Option<PathBuf>, Vec<Candidate>>::new();
    for mut candidate in candidates {
        let root = candidate.cwd.take().and_then(|dir| {
            cache
                .entry(dir.clone())
                .or_insert_with(|| project_root(&dir))
                .clone()
        });
        groups.entry(root).or_default().push(candidate);
    }
    let mut projects = Vec::with_capacity(groups.len());
    for (root, mut members) in groups {
        let name = root
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Проект не определён".to_owned());
        members.sort_by_key(|p| (std::cmp::Reverse(p.working_set), p.pid));
        projects.push(Project {
            root,
            name,
            cpu_percent: members.iter().map(|p| p.cpu_percent).sum(),
            working_set: members.iter().map(|p| p.working_set).sum(),
            private_bytes: members.iter().map(|p| p.private_bytes).sum(),
            members,
        });
    }
    projects.sort_by_key(|p| (p.root.is_none(), std::cmp::Reverse(p.working_set)));
    projects
}

pub fn usage(cpu: Option<f64>, ws: Option<u64>, private: Option<u64>) -> String {
    let cpu = cpu.map_or_else(|| "—".to_owned(), |v| format!("{v:.1}%"));
    let mb =
        |n: Option<u64>| n.map_or_else(|| "—".to_owned(), |n| format!("{:.1} МБ", n as f64 / 1e6));
    format!(
        "CPU {cpu}  ·  в ОЗУ {}  ·  выделено {}",
        mb(ws),
        mb(private)
    )
}

pub fn process_line(item: &Candidate) -> String {
    let stats = usage(item.cpu_percent, item.working_set, item.private_bytes);
    let flag = if item.eligible {
        ""
    } else {
        " · ниже обычного"
    };
    format!("{} · PID {}{flag}\t{stats}", item.name, item.pid)
}

#[cfg(test)]
mod tests;
