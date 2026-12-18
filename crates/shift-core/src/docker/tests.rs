mod batches;

use super::*;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
struct State {
    rows: Vec<Container>,
    reads: usize,
    calls: Vec<(String, Change)>,
    fail: Option<Change>,
    ignore: Option<Change>,
}

#[derive(Clone)]
struct Fake(Arc<Mutex<State>>);

impl Backend for Fake {
    fn inspect(&self, ids: &[String]) -> Result<Vec<Container>, String> {
        let mut s = self.0.lock().unwrap();
        s.reads += 1;
        Ok(s.rows
            .iter()
            .filter(|c| ids.contains(&c.id))
            .cloned()
            .collect())
    }

    fn apply(&self, id: &str, change: Change) -> Result<(), String> {
        let mut s = self.0.lock().unwrap();
        s.calls.push((id.into(), change));
        if s.fail == Some(change) {
            return Err("test rejection".into());
        }
        if s.ignore == Some(change) {
            return Ok(());
        }
        let row = s
            .rows
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or("unknown test container")?;
        match change {
            Change::Pause => row.paused = true,
            Change::Resume => row.paused = false,
            Change::Nano(value) => row.nano = value,
            Change::Quota { quota, period } => {
                row.quota = quota;
                row.period = period;
            }
        }
        Ok(())
    }
}

struct Lab {
    dir: PathBuf,
    fake: Fake,
}

fn container(n: usize) -> Container {
    Container {
        id: format!("{n:064x}"),
        name: format!("service-{n}"),
        started: "2026-12-16T11:00:00.000000000Z".into(),
        running: true,
        paused: false,
        nano: 1_000_000_000,
        quota: 0,
        period: 0,
    }
}

fn choice(c: &Container, milli: u32) -> Choice {
    Choice {
        id: c.id.clone(),
        started: c.started.clone(),
        mode: if milli == 0 { Mode::Pause } else { Mode::Cpu },
        milli,
    }
}

impl Lab {
    fn new() -> Self {
        let ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("shift-docker-mgr-{}-{ns}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let state = State {
            rows: (1..=3).map(container).collect(),
            ..State::default()
        };
        Self {
            dir,
            fake: Fake(Arc::new(Mutex::new(state))),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.fake.0.lock().unwrap()
    }

    fn manager(&self) -> Manager {
        let mut m = Manager::new(&self.dir, false);
        m.backend = Box::new(self.fake.clone());
        m
    }

    fn plan(&self) -> Vec<Entry> {
        let s = self.state();
        select(&s.rows, &[choice(&s.rows[0], 0), choice(&s.rows[1], 500)]).unwrap()
    }

    fn chosen(&self) -> Manager {
        let mut m = self.manager();
        m.choose(self.plan()).unwrap();
        m
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.dir.join("docker-recovery.json"));
        fs::remove_dir(&self.dir).unwrap();
    }
}

#[test]
fn default_and_isolated_managers_never_query_docker() {
    let lab = Lab::new();
    let mut m = lab.manager();
    m.game().unwrap();
    m.work().unwrap();
    let mut isolated = Manager::new(&lab.dir, true);
    isolated.backend = Box::new(lab.fake.clone());
    assert!(isolated.choose(lab.plan()).is_err());
    journal::save(&lab.dir, &lab.plan()).unwrap();
    isolated.work().unwrap();
    assert_eq!(lab.state().reads, 0);
    assert_eq!(journal::load(&lab.dir).unwrap(), lab.plan());
}

#[test]
fn only_selected_containers_change_and_switches_are_idempotent() {
    let lab = Lab::new();
    let mut m = lab.chosen();
    assert!(m.choose_and_save(vec![], |_| Err("disk".into())).is_err());
    assert_eq!(m.status().items.len(), 2);
    assert!(lab.state().calls.is_empty());
    m.game().unwrap();
    m.game().unwrap();
    assert!(m.choose(vec![]).is_err());
    assert_eq!(m.report.rows().len(), 2);
    assert!(m.report.rows().iter().all(|r| r.ok));
    assert_eq!(m.status().pending, 2);
    assert_eq!(lab.state().calls.len(), 2);
    assert!(lab.state().rows[0].paused);
    assert_eq!(lab.state().rows[1].nano, 500_000_000);
    assert_eq!(lab.state().rows[2], container(3));
    m.work().unwrap();
    m.work().unwrap();
    assert_eq!(lab.state().calls.len(), 4);
    assert_eq!(lab.state().rows, [container(1), container(2), container(3)]);
    assert!(journal::load(&lab.dir).unwrap().is_empty());
}

#[test]
fn partial_failures_and_false_success_roll_back_the_other_change() {
    for ignored in [false, true] {
        let lab = Lab::new();
        let mut m = lab.chosen();
        let cap = Some(Change::Nano(500_000_000));
        if ignored {
            lab.state().ignore = cap
        } else {
            lab.state().fail = cap
        }
        assert!(m.game().is_err());
        assert!(!m.active());
        assert!(
            lab.state()
                .calls
                .contains(&(container(1).id, Change::Resume))
        );
        assert_eq!(lab.state().rows, [container(1), container(2), container(3)]);
        assert!(journal::load(&lab.dir).unwrap().is_empty());
    }
}

#[test]
fn work_retries_only_the_failed_restore() {
    let lab = Lab::new();
    let mut m = lab.chosen();
    m.game().unwrap();
    lab.state().fail = Some(Change::Resume);
    assert!(m.work().is_err());
    assert_eq!(m.status().pending, 1);
    let pending = journal::load(&lab.dir).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].original.id, container(1).id);
    lab.state().fail = None;
    lab.state().calls.clear();
    m.work().unwrap();
    assert_eq!(lab.state().calls, [(container(1).id, Change::Resume)]);
    assert!(!m.active());
}

#[test]
fn crash_recovery_only_reverts_applied_changes_and_keeps_selection_empty() {
    let lab = Lab::new();
    journal::save(&lab.dir, &lab.plan()).unwrap();
    lab.state().rows[1].nano = 500_000_000;
    let mut m = lab.manager();
    m.work().unwrap();
    assert!(!m.selected());
    assert_eq!(
        lab.state().calls,
        [(container(2).id, Change::Nano(1_000_000_000))]
    );
    assert!(journal::load(&lab.dir).unwrap().is_empty());
}

#[test]
fn reject_existing_pauses_lower_caps_and_stale_selections_before_any_change() {
    let lab = Lab::new();
    let mut m = lab.chosen();
    let mut replaced = container(2);
    replaced.id = container(4).id;
    let mut restarted = container(2);
    restarted.started = "new".into();
    let mut paused = container(2);
    paused.paused = true;
    let mut lower = container(2);
    lower.nano = 250_000_000;
    for invalid in [replaced, restarted, paused.clone(), lower.clone()] {
        lab.state().rows[1] = invalid;
        assert!(m.game().is_err());
    }
    let request = choice(&paused, 0);
    assert!(select(&[paused], &[request]).is_err());
    let request = choice(&lower, 500);
    assert!(select(&[lower], &[request]).is_err());
    assert!(lab.state().calls.is_empty());

    // Confirming the same choice from a fresh snapshot updates the baseline.
    lab.state().rows[1].nano = 2_000_000_000;
    assert!(m.game().is_err());
    m.choose(lab.plan()).unwrap();
    m.game().unwrap();
    m.work().unwrap();
    assert_eq!(lab.state().rows[1].nano, 2_000_000_000);
}

#[test]
fn restored_profile_never_resumes_new_runs_or_rewrites_external_limits() {
    let lab = Lab::new();
    let mut m = lab.chosen();
    m.game().unwrap();
    lab.state().rows[0].started = "another-run".into();
    lab.state().rows[1].nano = 700_000_000;
    lab.state().calls.clear();
    assert!(m.work().is_err());
    assert!(!m.active());
    assert!(lab.state().calls.is_empty());
    assert!(lab.state().rows[0].paused);
    assert_eq!(lab.state().rows[1].nano, 700_000_000);
}

#[test]
fn quota_survives_same_id_restart_but_name_reuse_does_not_transfer_a_pause() {
    for (period, old, limit, restored) in [(0, 0, 50_000, -1), (50_000, 55_000, 25_000, 55_000)] {
        let lab = Lab::new();
        lab.state().rows[1] = Container {
            period,
            quota: old,
            nano: 0,
            ..container(2)
        };
        let mut m = lab.chosen();
        m.game().unwrap();
        assert_eq!(lab.state().rows[1].quota, limit);
        lab.state().rows[0].id = container(4).id;
        lab.state().rows[1].started = "another-run".into();
        lab.state().calls.clear();
        m.work().unwrap();
        let expected = Change::Quota {
            quota: restored,
            period,
        };
        assert_eq!(lab.state().calls, [(container(2).id, expected)]);
        assert!(lab.state().rows[0].paused);
    }
}
