//! Attribute only active containers. Keep exact identities and limits in memory.
use crate::{
    docker::{Container, Entry, api},
    session::{Rule, State},
};
use std::time::Instant;

#[derive(Default, PartialEq, Eq)]
pub(crate) struct Rules {
    changes: Vec<Entry>,
    all: Rule,
    since: Option<String>,
}
impl From<&State> for Rules {
    fn from(s: &State) -> Self {
        Self {
            changes: s.docker.changes.clone(),
            all: s.policies.docker.clone(),
            since: s.game_since.clone(),
        }
    }
}

fn later(started: &str, since: Option<&str>) -> bool {
    let Some(since) = since else { return false };
    // Compare UTC timestamps at millisecond resolution. Never compare a timezone offset as UTC.
    let Some(utc) = started.strip_suffix('Z') else {
        return false;
    };
    let (base, sub) = utc.split_once('.').unwrap_or((utc, ""));
    if base.len() != 19 || !sub.bytes().all(|b| b.is_ascii_digit()) || since.len() != 23 {
        return false;
    }
    let padded = format!("{sub}000");
    format!("{base}.{}", &padded[..3]).as_str() > since
}

impl Rules {
    fn reason(&self, c: &Container) -> Option<&'static str> {
        if !c.running || c.paused {
            return None;
        }
        if let Some(original) = self.changes.iter().find(|e| e.choice.id == c.id) {
            if original.applied(c) {
                return None;
            }
            return Some(if original.choice.started != c.started {
                "restarted"
            } else {
                "docker_changed"
            });
        }
        if self.all.enabled && self.all.except.contains(&c.name) {
            return Some("docker_except");
        }
        if later(&c.started, self.since.as_deref()) {
            return Some("late");
        }
        Some(if self.all.enabled {
            "unpaused"
        } else {
            "unselected"
        })
    }
}

#[derive(Default)]
pub(super) struct Hot {
    items: Vec<(u32, String, String, String, String)>,
    pub(super) missing: bool,
}

impl Hot {
    pub fn add(&mut self, id: &str, name: &str, project: &str, cpu: &str, ram: &str) {
        let Ok(value) = cpu.parse::<f64>() else {
            self.missing = true;
            return;
        };
        if value >= 1.0 {
            self.items.push((
                (value * 100.).round() as u32,
                id.into(),
                name.into(),
                project.into(),
                ram.into(),
            ));
        }
    }

    // Use the existing Docker worker and its deadline, never the tray thread.
    // Short IDs in CSV are display-only. Inspection uses validated full IDs.
    pub fn report(mut self, rules: &Rules, deadline: Instant) -> String {
        self.items.sort_unstable_by(|a, b| b.cmp(a));
        let mut rows = Vec::new();
        let partial = self.items.len() > 4;
        for (cpu, id, name, project, ram) in self.items.into_iter().take(4) {
            let reason = if rules.all.enabled && rules.all.except.contains(&name) {
                "docker_except"
            } else if Instant::now() >= deadline {
                "docker_unknown"
            } else {
                match api::inspect_until(&id, Some(deadline)) {
                    Ok(Some(c)) if c.name == name => match rules.reason(&c) {
                        None => continue,
                        Some(reason) => reason,
                    },
                    _ => "docker_unknown",
                }
            };
            rows.push(format!(
                "{}~{name}~{project}~{:.2}~{ram}~{reason}~0",
                &id[..12],
                f64::from(cpu) / 100.
            ));
        }
        if partial || self.missing {
            rows.push("partial".into())
        }
        if rows.is_empty() {
            "empty".into()
        } else {
            rows.join("|")
        }
    }
}

#[cfg(test)]
mod tests;
