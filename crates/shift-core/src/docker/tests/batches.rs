use super::*;

fn group(lab: &Lab, count: usize) -> Vec<Entry> {
    let rows = (1..=count).map(container).collect::<Vec<_>>();
    let choices = rows.iter().map(|c| choice(c, 0)).collect::<Vec<_>>();
    let plan = select(&rows, &choices).unwrap();
    lab.state().rows = rows;
    plan
}

struct Interrupted {
    fake: Fake,
    bad_inspect: Option<String>,
}

impl Backend for Interrupted {
    fn inspect(&self, ids: &[String]) -> Result<Vec<Container>, String> {
        if self
            .bad_inspect
            .as_ref()
            .is_some_and(|bad| ids.contains(bad))
        {
            return Err("inspect timeout".into());
        }
        self.fake.inspect(ids)
    }

    fn apply(&self, id: &str, change: Change) -> Result<(), String> {
        if id == container(4).id && change == Change::Pause {
            // Another operator pauses the fifth container while the first
            // batch fails. The second batch must never appear in our journal.
            self.fake.0.lock().unwrap().rows[4].paused = true;
            return Err("test failure".into());
        }
        self.fake.apply(id, change)
    }
}

#[test]
fn aborted_entry_never_undoes_an_external_pause_in_an_unissued_batch() {
    let lab = Lab::new();
    let mut m = lab.manager();
    m.choose(group(&lab, 5)).unwrap();
    m.backend = Box::new(Interrupted {
        fake: lab.fake.clone(),
        bad_inspect: None,
    });
    assert!(m.game().is_err());
    assert!(!m.active());
    assert!(journal::load(&lab.dir).unwrap().is_empty());
    let state = lab.state();
    assert!(state.rows[..4].iter().all(|c| !c.paused));
    assert!(state.rows[4].paused);
    assert!(state.calls.iter().all(|(id, _)| id != &container(5).id));
}

#[test]
fn later_save_failure_reverts_the_published_prefix_and_keeps_failed_restores() {
    let lab = Lab::new();
    for fail_restore in [false, true] {
        let mut m = lab.manager();
        let mut plan = group(&lab, 5);
        // The first batch fits. The fifth record would exceed the journal limit.
        plan[4].original.name = "x".repeat(256 * 1024);
        lab.state().rows[4].name.clone_from(&plan[4].original.name);
        m.choose(plan).unwrap();
        lab.state().fail = fail_restore.then_some(Change::Resume);
        let err = m.game().unwrap_err();
        assert!(err.contains("docker-recovery.json"));
        let pending = journal::load(&lab.dir).unwrap();
        assert_eq!(pending.len(), if fail_restore { 4 } else { 0 });
        assert_eq!(m.status().pending, pending.len());
        assert_eq!(
            lab.state().rows.iter().filter(|r| r.paused).count(),
            pending.len()
        );
        assert!(!lab.state().rows[4].paused);
        assert!(
            lab.state()
                .calls
                .iter()
                .all(|(id, _)| id != &container(5).id)
        );
        lab.state().fail = None;
        m.work().unwrap();
        assert!(lab.state().rows.iter().all(|r| !r.paused));
    }
}

#[test]
fn one_failed_inspect_leaves_only_that_container_pending_across_restart() {
    let lab = Lab::new();
    let mut m = lab.manager();
    m.choose(group(&lab, 21)).unwrap();
    m.game().unwrap();
    assert!(lab.state().rows.iter().all(|c| c.paused));
    m.backend = Box::new(Interrupted {
        fake: lab.fake.clone(),
        bad_inspect: Some(container(2).id),
    });
    assert!(m.work().is_err());
    assert_eq!(m.status().pending, 1);
    assert_eq!(
        journal::load(&lab.dir).unwrap()[0].choice.id,
        container(2).id
    );
    assert!(
        lab.state()
            .rows
            .iter()
            .all(|c| c.paused == (c.id == container(2).id))
    );
    lab.state().calls.clear();
    lab.manager().work().unwrap();
    assert_eq!(lab.state().calls, [(container(2).id, Change::Resume)]);
    assert!(journal::load(&lab.dir).unwrap().is_empty());
}

#[test]
fn automatic_pause_uses_new_runs_skips_exceptions_and_preserves_manual_plan() {
    let lab = Lab::new();
    let mut m = lab.manager();
    m.choose(lab.plan()).unwrap();
    let manual = m.status().items;
    let mut rows: Vec<_> = (1..=4).map(container).collect();
    rows[0].paused = true;
    rows[2].running = false;
    rows[1].id = container(99).id;
    lab.state().rows = rows.clone();
    let except = [rows[1].name.clone()].into_iter().collect();
    m.pause_snapshot(&rows, &except, std::time::Instant::now())
        .unwrap();
    assert_eq!(m.status().pending, 1);
    assert_eq!(m.status().items, manual);
    m.work().unwrap();
    let id = rows[3].id.clone();
    assert_eq!(
        lab.state().calls,
        [(id.clone(), Change::Pause), (id, Change::Resume)]
    );
    assert_eq!(lab.state().rows, rows);
}

#[test]
fn renamed_before_pause_or_over_limit_never_applies_a_partial_rule() {
    let lab = Lab::new();
    let mut m = lab.manager();
    let rows = lab.state().rows.clone();
    lab.state().rows[0].name = "renamed".into();
    let many: Vec<_> = (1..=65).map(container).collect();
    for snapshot in [rows, many] {
        assert!(
            m.pause_snapshot(&snapshot, &Default::default(), std::time::Instant::now())
                .is_err()
        );
    }
    assert!(lab.state().calls.is_empty());
}
