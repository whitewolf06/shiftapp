use super::{Project, canonical, on_local_drive, snapshot};
use std::{
    collections::BTreeSet,
    fs::File,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct Selection {
    pub members: Vec<(u32, u64)>,
    pub label: String,
    pub roots: BTreeSet<PathBuf>,
}

impl Project {
    pub fn eligible(&self) -> impl Iterator<Item = (u32, u64)> + '_ {
        self.members
            .iter()
            .filter(|item| item.eligible)
            .map(|item| (item.pid, item.creation))
    }
}

impl Selection {
    pub fn from_path(path: &Path, inventory: Option<&Path>) -> Result<Self, String> {
        let root = on_local_drive(path)
            .then(|| canonical(path))
            .flatten()
            .ok_or("Выберите существующую папку проекта на локальном диске.")?;
        let projects = snapshot()?;
        let project = projects
            .iter()
            .find(|p| p.root.as_ref() == Some(&root))
            .ok_or("У проекта нет подходящих процессов. Проверьте путь к корню.")?;
        if let Some(path) = inventory {
            let file = File::create_new(path).map_err(|e| e.to_string())?;
            serde_json::to_writer_pretty(file, &[project]).map_err(|e| e.to_string())?;
        }
        Self::checked(&projects, &project.eligible().collect())
            .and_then(|s| s.watch(&projects, &[root]))
            .ok_or_else(|| {
                "Все процессы проекта уже работают с пониженным приоритетом.".to_string()
            })
    }

    /// A checked PID alone is never consent to follow the whole project.
    pub fn watch(mut self, projects: &[Project], roots: &[PathBuf]) -> Option<Self> {
        for root in roots {
            let p = projects.iter().find(|p| p.root.as_ref() == Some(root))?;
            if p.eligible().next().is_none() || !p.eligible().all(|id| self.members.contains(&id)) {
                return None;
            }
            // Only keep the canonical root produced by the trusted inventory.
            if !self.roots.insert(p.root.clone()?) {
                return None;
            }
        }
        Some(self)
    }

    pub fn checked(projects: &[Project], selected: &BTreeSet<(u32, u64)>) -> Option<Self> {
        let mut sources = Vec::new();
        let mut members = Vec::new();
        for project in projects {
            let before = members.len();
            members.extend(project.eligible().filter(|id| selected.contains(id)));
            if members.len() != before {
                sources.push(project);
            }
        }
        if members.len() != selected.len() || members.is_empty() {
            return None;
        }
        let label = match sources.as_slice() {
            [project] if project.root.is_some() => project.name.clone(),
            [_] => "Без проекта".into(),
            _ => "Выбранная группа".into(),
        };
        Some(Self {
            members,
            label,
            roots: BTreeSet::new(),
        })
    }
}
