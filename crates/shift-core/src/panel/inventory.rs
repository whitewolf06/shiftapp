use super::bridge::{Answer, Member};
use crate::{
    projects::{self, Project, Selection},
    tcp,
};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

#[derive(Default)]
pub(super) struct Catalog {
    busy: AtomicBool,
    projects: Mutex<Vec<Project>>,
}

impl Catalog {
    pub fn load(self: &Arc<Self>, answer: Answer) {
        if self.busy.swap(true, Ordering::AcqRel) {
            answer.send(Err("Уже обновляем список.".into()));
            return;
        }
        let catalog = self.clone();
        // Keep process enumeration and the CPU interval off both UI threads.
        let job = thread::Builder::new()
            .name("panel-projects".into())
            .spawn(move || {
                let result = catalog.snapshot();
                catalog.busy.store(false, Ordering::Release);
                answer.send(result);
            });
        if job.is_err() {
            self.busy.store(false, Ordering::Release);
        }
    }

    fn snapshot(&self) -> Result<Value, String> {
        let list = projects::snapshot()?;
        let ports = tcp::snapshot().ok();
        let mut data = serde_json::to_value(&list).map_err(|e| e.to_string())?;
        for (row, p) in data.as_array_mut().unwrap().iter_mut().zip(&list) {
            for (job, m) in row["members"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .zip(&p.members)
            {
                // Never round a Windows FILETIME through a JavaScript number.
                job["creation"] = Value::String(m.creation.to_string());
                let listen = ports
                    .as_ref()
                    .and_then(|table| table.get(&m.pid))
                    .map(|n| &n.ports[..])
                    .unwrap_or_default();
                job["ports"] = serde_json::json!(listen);
            }
        }
        *self.projects.lock().unwrap() = list;
        Ok(data)
    }

    pub fn selection(&self, members: &[Member], watch: &[PathBuf]) -> Option<Selection> {
        let requested: BTreeSet<_> = members
            .iter()
            .map(|m| Some((m.pid, m.creation.parse::<u64>().ok()?)))
            .collect::<Option<_>>()?;
        if requested.len() != members.len() {
            return None;
        }
        // The engine will recheck handles and creation times again at application.
        let projects = self.projects.lock().unwrap();
        Selection::checked(&projects, &requested)?.watch(&projects, watch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::targets::Candidate;
    #[test]
    fn selection_requires_known_eligible_process_and_exact_start() {
        let catalog = Catalog::default();
        let mut requested = Member {
            pid: 8123,
            creation: "134216130449999999".into(),
        };
        let select = |m: &Member| catalog.selection(std::slice::from_ref(m), &[]).is_some();
        assert!(!select(&requested));
        catalog.projects.lock().unwrap().push(Project {
            root: None,
            name: "test".into(),
            cpu_percent: None,
            working_set: None,
            private_bytes: None,
            members: vec![Candidate {
                pid: 8123,
                creation: 134216130449999999,
                name: "node.exe".into(),
                parent_pid: 1,
                cpu_percent: None,
                working_set: None,
                private_bytes: None,
                eligible: true,
                cwd: None,
            }],
        });
        assert!(select(&requested));
        requested.creation = "134216130450000000".into();
        assert!(!select(&requested));
        requested.creation = "134216130449999999".into();
        catalog.projects.lock().unwrap()[0].members[0].eligible = false;
        assert!(!select(&requested));
    }
}
