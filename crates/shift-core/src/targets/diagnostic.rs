//! Only verified process identities are eligible for label and priority queries.
use super::{cwd, identity, metrics, task};
use std::path::PathBuf;
use windows::{Win32::Foundation::HANDLE, core::Owned};

pub(crate) struct DiagnosticProject {
    pub root: PathBuf,
    pub title: String,
    pub build: bool,
    pub worktree: bool,
}
impl DiagnosticProject {
    pub fn label(&self) -> String {
        if self.build {
            format!("{} · сборка или тест", self.title)
        } else {
            self.title.clone()
        }
    }
}

fn current(pid: u32, creation: u64, name: &str) -> Option<Owned<HANDLE>> {
    let owner = identity::current().ok()?;
    let handle = identity::verified(pid, name, &owner, &mut vec![0; 32768])?;
    (metrics::Sample::read(&handle)?.creation == creation).then_some(handle)
}

pub(crate) fn lowered((pid, creation): (u32, u64), name: &str, eco: bool) -> Option<bool> {
    let handle = current(pid, creation, name)?;
    if eco {
        return super::apps::eco_active(&handle);
    }
    metrics::eligible(&handle).map(|eligible| !eligible)
}

pub(crate) fn diagnostic_project(pid: u32, creation: u64, name: &str) -> Option<DiagnosticProject> {
    let exe = name.to_ascii_lowercase();
    if !task::candidate(&exe) {
        return None;
    }
    let handle = current(pid, creation, name)?;
    let root = crate::projects::project_root(&cwd::read(pid, creation)?)?;
    let title = root.file_name()?.to_str()?;
    if title.len() > 80
        || !title
            .chars()
            .all(|c| c.is_alphanumeric() || " -._".contains(c))
    {
        return None;
    }
    let build = cwd::task(pid, creation, &exe).unwrap_or(false);
    let worktree = crate::forgotten::worktree(&root)
        || root
            .join(".git")
            .symlink_metadata()
            .is_ok_and(|m| m.is_file());
    identity::alive(&handle).then_some(DiagnosticProject {
        title: title.to_owned(),
        root,
        build,
        worktree,
    })
}
