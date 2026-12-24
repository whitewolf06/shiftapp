//! Attribute individual deltas, never the CPU of a whole parent tree to one PID.
use super::{Identity, Process, detail::Detail, percent, safe_name, wsl};
use crate::{
    session::{Rule, State},
    targets::{self, DiagnosticProject},
};
use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    sync::Arc,
};

#[derive(Default)]
pub(crate) struct Rules {
    applied: BTreeSet<Identity>,
    apps: BTreeSet<Identity>,
    eco: BTreeSet<Identity>,
    selected: BTreeSet<Identity>,
    roots: BTreeSet<PathBuf>,
    node: Rule,
    pub docker: Arc<crate::docker::stats::outside::Rules>,
}
impl From<&State> for Rules {
    fn from(s: &State) -> Self {
        Self {
            applied: s.applied.iter().chain(&s.apps.low).copied().collect(),
            apps: s.apps.low.iter().copied().collect(),
            eco: s.apps.eco.iter().copied().collect(),
            selected: s.members.iter().copied().collect(),
            roots: s.roots.clone(),
            node: s.policies.node.clone(),
            docker: Arc::new(s.into()),
        }
    }
}

impl Rules {
    fn reason(
        &self,
        id: Identity,
        name: &str,
        project: Option<&DiagnosticProject>,
    ) -> &'static str {
        if self.selected.contains(&id) {
            return "failed";
        }
        let Some(project) = project else { return "app" };
        if self.node.enabled {
            if !name.eq_ignore_ascii_case("node.exe") {
                return "non_node";
            }
            if self.node.except.iter().any(|s| {
                project
                    .root
                    .as_os_str()
                    .eq_ignore_ascii_case(std::ffi::OsStr::new(s))
            }) {
                return "node_except";
            }
            return "missed";
        }
        if !self.roots.contains(&project.root) {
            return if project.worktree {
                "worktree"
            } else {
                "project"
            };
        }
        if project.build { "missed" } else { "manual" }
    }
}

// Absence means no baseline. "empty" is a measured interval without matching consumers.
pub(super) fn report(
    processes: &[Process<'_>],
    previous: &HashMap<Identity, u64>,
    capacity: Option<u64>,
    foreground: Option<u32>,
    rules: &Rules,
    detail: &mut Detail,
) -> Option<String> {
    let total = capacity.filter(|&v| v > 0 && !previous.is_empty())?;
    let session = processes
        .iter()
        .find(|p| p.key.0 == std::process::id())?
        .session;
    let mut hot = Vec::new();
    for p in processes {
        if p.key.0 == 0 || p.key.0 == std::process::id() || (p.session != 0 && p.session != session)
        {
            continue;
        }
        let Some(delta) = previous.get(&p.key).and_then(|v| p.ticks.checked_sub(*v)) else {
            continue;
        };
        if delta.saturating_mul(100) < total {
            continue;
        }
        hot.push((delta, p));
    }
    hot.sort_unstable_by_key(|(used, p)| std::cmp::Reverse((*used, p.key)));
    let mut lines = Vec::new();
    for (used, p) in hot {
        let name = safe_name(p.name).unwrap_or_else(|| "PID".into());
        let mut title = "";
        let mut build = false;
        let eco = rules.eco.contains(&p.key);
        let reason = if rules.applied.contains(&p.key) || eco {
            match targets::lowered(p.key, &name, eco) {
                Some(true) => continue,
                Some(false) if eco => "eco_changed",
                Some(false) if rules.apps.contains(&p.key) => "app_changed",
                Some(false) => "changed",
                None => "unknown",
            }
        } else if wsl::is_vm(p.name) {
            "wsl"
        } else if p.session == 0 {
            "system"
        } else if foreground == Some(p.key.0) {
            "foreground"
        } else {
            let info = detail.info(p, &name);
            if let Some(project) = info {
                title = &project.title;
                build = project.build;
            }
            if info.is_none() && targets::apps::supported(&name) {
                "desktop"
            } else {
                rules.reason(p.key, &name, info)
            }
        };
        let cpu = percent(used, Some(total))?;
        lines.push(format!(
            "{}~{name}~{title}~{cpu:.2}~{}~{reason}~{}",
            p.key.0,
            p.ws >> 20,
            u8::from(build)
        ));
        if lines.len() == 5 {
            break;
        }
    }
    Some(if lines.is_empty() {
        "empty".into()
    } else {
        lines.join("|")
    })
}

#[cfg(test)]
mod tests;
