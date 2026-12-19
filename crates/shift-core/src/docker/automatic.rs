use super::{Choice, Container, Manager, Mode, list, select};
use std::{collections::BTreeSet, time::Instant};

impl Manager {
    pub fn pause_all(&mut self, except: &BTreeSet<String>) -> Result<(), String> {
        if self.isolated {
            return Err("Изолированная копия не управляет Docker.".into());
        }
        let start = Instant::now();
        let rows: Vec<_> = list()?.into_iter().map(|r| r.container).collect();
        super::api::check_members(&rows)?;
        self.pause_snapshot(&rows, except, start)
    }

    pub(super) fn pause_snapshot(
        &mut self,
        rows: &[Container],
        except: &BTreeSet<String>,
        start: Instant,
    ) -> Result<(), String> {
        let choices: Vec<_> = rows
            .iter()
            .filter(|c| c.running && !c.paused && !except.contains(&c.name))
            .map(|c| Choice {
                id: c.id.clone(),
                started: c.started.clone(),
                mode: Mode::Pause,
                milli: 0,
            })
            .collect();
        // Keep the manual plan unchanged, even on partial failure and rollback.
        self.game_plan(&select(rows, &choices)?, start)
    }
}
