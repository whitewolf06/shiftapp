use super::{Session, State, settings};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

const FILE: &str = "policies-v1.json";

#[derive(Clone, Default, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rule {
    pub enabled: bool,
    pub except: BTreeSet<String>,
}

#[derive(Clone, Default, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Policies {
    pub node: Rule,
    pub docker: Rule,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Scope {
    Node,
    Docker,
}

impl Policies {
    pub fn any(&self) -> bool {
        self.docker.enabled || self.node.enabled
    }

    pub fn label(&self) -> &'static str {
        match (self.node.enabled, self.docker.enabled) {
            (true, true) => "Авто · Node.js и Docker",
            (true, false) => "Авто · Node.js",
            (false, true) => "Авто · Docker",
            _ => "",
        }
    }

    fn validate(&self, isolated: bool) -> Result<(), String> {
        if isolated && self.any() {
            return Err("Общие правила недоступны в тестовой копии.".into());
        }
        if self.node.except.len() > 256
            || self.docker.except.len() > 256
            || self.node.except.iter().any(|s| {
                let p = Path::new(s);
                !p.is_absolute()
                    || !crate::projects::on_local_drive(p)
                    || s.len() > 4096
                    || s.contains(['/', '\0'])
                    || p.components().any(|c| c == std::path::Component::ParentDir)
            })
            || self.docker.except.iter().any(|s| {
                s.is_empty()
                    || s.len() > 256
                    || !s
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
            })
        {
            return Err("Проверь список исключений для игрового режима.".into());
        }
        Ok(())
    }
}

impl State {
    pub fn has_targets(&self) -> bool {
        self.agents.enabled()
            || !self.apps.rules.is_empty()
            || self.policies.any()
            || self.target.is_some()
            || !self.roots.is_empty()
            || !self.docker.items.is_empty()
    }
}

impl Session {
    pub(super) fn configure_agents(
        &mut self,
        cfg: shift_core::agents::Settings,
    ) -> Result<(), String> {
        let old = self.agents.settings();
        settings::store(&self.dir, "agents-v1.json", &cfg)?;
        if let Err(error) = self.agents.configure(&self.dir, cfg) {
            settings::store(&self.dir, "agents-v1.json", &old)?;
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn load_policies(&mut self) -> Result<(), String> {
        let saved: Policies = settings::load(&self.dir, FILE)?;
        saved.validate(self.auto.status.isolated)?;
        self.engine.use_automatic_only(saved.node.enabled);
        self.policies = saved;
        Ok(())
    }

    pub(super) fn set_rule(&mut self, scope: Scope, rule: Rule) -> Result<(), String> {
        self.engine.require_work()?;
        let mut next = self.policies.clone();
        match scope {
            Scope::Node => next.node = rule,
            Scope::Docker => next.docker = rule,
        }
        next.validate(self.auto.status.isolated)?;
        settings::store(&self.dir, FILE, &next)?;
        self.engine.use_automatic_only(next.node.enabled);
        self.policies = next;
        Ok(())
    }

    pub(super) fn watch_scope(&self) -> crate::targets::monitor::Scope {
        use crate::targets::monitor::Scope;
        if self.policies.node.enabled {
            Scope::NodeExcept(
                self.policies
                    .node
                    .except
                    .iter()
                    .map(PathBuf::from)
                    .collect(),
            )
        } else {
            Scope::Projects(self.roots.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_are_opt_in_validated_and_persist_separately() {
        let dir = std::env::temp_dir().join(format!("shift-rules-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut p: Policies = settings::load(&dir, FILE).unwrap();
        assert!(!p.any());
        p.docker.enabled = true;
        p.docker.except.insert("keep-db-1".into());
        p.node.except.insert(dir.to_string_lossy().into_owned());
        assert!(p.validate(false).is_ok());
        assert!(p.validate(true).is_err());
        settings::store(&dir, FILE, &p).unwrap();
        let saved: Policies = settings::load(&dir, FILE).unwrap();
        assert!(saved.docker.enabled && !saved.node.enabled);
        assert!(saved.docker.except.contains("keep-db-1"));
        assert_eq!(saved.node.except, p.node.except);
        p.node.except.insert("relative".into());
        assert!(p.validate(false).is_err());
        p.node.except.clear();
        p.docker.except.insert("*".into());
        assert!(p.validate(false).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
