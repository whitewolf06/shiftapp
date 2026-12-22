use super::*;
use std::os::windows::fs::OpenOptionsExt;
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;

fn identity(process: &Process) -> (u32, u64) {
    (process.target.pid, process.target.creation)
}

#[test]
fn forget_only_the_exact_exited_instance_in_work_mode() {
    let first = Fixture::new();
    let second = Fixture::new();
    let a = first.process();
    let b = second.process();
    let members = [identity(&a), identity(&b)];
    let mut engine = first.engine();
    engine.select_group(&members).unwrap();
    assert!(
        engine
            .select_and_save(&[identity(&a)], || Err("disk".into()))
            .is_err()
    );
    assert_eq!(engine.identities(), members);
    engine.game().unwrap();
    assert_eq!(engine.report.rows().len(), 2);
    assert!(engine.report.rows().iter().all(|r| r.ok));
    engine.forget_exited(a.target.pid, a.target.creation);
    assert_eq!(engine.identities(), members);
    engine.work().unwrap();
    engine.forget_exited(a.target.pid, a.target.creation + 1);
    assert_eq!(engine.identities(), members);
    engine.forget_exited(a.target.pid, a.target.creation);
    assert_eq!(engine.identities(), [identity(&b)]);
}

#[test]
fn selection_is_atomic_and_bound_to_the_confirmed_snapshot() {
    let first = Fixture::new();
    let second = Fixture::new();
    let mut engine = first.engine();
    let a = first.process();
    let b = second.process();
    let id = identity(&b);
    engine.select(a.target.pid).unwrap();

    for invalid in [
        vec![],
        vec![id, id],
        vec![id, (a.target.pid, a.target.creation + 1)],
        vec![id, (std::process::id(), 1)],
    ] {
        assert!(engine.select_group(&invalid).is_err());
        assert_eq!(engine.identities(), vec![identity(&a)]);
    }
    b.set_and_verify(Priority::BelowNormal).unwrap();
    assert!(engine.select_group(&[identity(&a), id]).is_err());
    assert_eq!(engine.targets(), vec![a.target.pid]);
    assert_eq!(a.priority().unwrap(), Priority::Normal);
    assert_eq!(b.priority().unwrap(), Priority::BelowNormal);
    assert_eq!(engine.pending_count(), 0);
}

#[test]
fn restored_group_keeps_each_original_priority_and_ignores_same_name_sibling() {
    let first = Fixture::new();
    let second = Fixture::new();
    let sibling = Fixture::new();
    let a = first.process();
    let b = second.process();
    b.set_and_verify(Priority::AboveNormal).unwrap();
    let members = [identity(&b), identity(&a)];
    let mut engine = first.engine();
    engine.select_group(&members).unwrap();
    assert_eq!(engine.identities(), members);
    assert_eq!(engine.target(), Some(b.target.pid));
    assert_eq!(b.priority().unwrap(), Priority::AboveNormal);
    assert!(engine.applied_identities().is_empty());
    engine.game().unwrap();
    engine.game().unwrap();
    assert_eq!(engine.applied_identities(), members);
    assert_eq!(engine.pending_count(), 2);
    assert_eq!(journal::load(&first.dir).unwrap().len(), 2);
    assert!(engine.select_group(&[identity(&a)]).is_err());
    assert_eq!(engine.identities(), members);
    assert_eq!(a.priority().unwrap(), Priority::BelowNormal);
    assert_eq!(b.priority().unwrap(), Priority::BelowNormal);
    assert_eq!(sibling.process().priority().unwrap(), Priority::Normal);
    drop(engine);

    let mut restarted = first.engine();
    restarted.recover().unwrap();
    assert_eq!(restarted.identities(), members);
    assert_eq!(restarted.pending_count(), 0);
    assert_eq!(a.priority().unwrap(), Priority::Normal);
    assert_eq!(b.priority().unwrap(), Priority::AboveNormal);
    assert_eq!(sibling.process().priority().unwrap(), Priority::Normal);
    restarted.game().unwrap();
    restarted.work().unwrap();
    restarted.work().unwrap();
}

#[test]
fn one_dead_member_does_not_prevent_apply_or_replace_it_with_a_sibling() {
    let first = Fixture::new();
    let mut dead = Fixture::new();
    let a = first.process();
    let b = dead.process();
    let mut engine = first.engine();
    engine.select_group(&[identity(&b), identity(&a)]).unwrap();
    dead.stop();
    let sibling = Fixture::new();
    let error = engine.game().unwrap_err();
    assert!(error.contains("1 из 2") && error.contains(&b.target.pid.to_string()));
    assert_eq!(engine.pending_count(), 1);
    assert_eq!(engine.targets(), vec![a.target.pid]);
    assert_eq!(a.priority().unwrap(), Priority::BelowNormal);
    assert_eq!(sibling.process().priority().unwrap(), Priority::Normal);
    engine.work().unwrap();
    assert_eq!(a.priority().unwrap(), Priority::Normal);
}

#[test]
fn interrupted_group_keeps_external_edits_and_finishes_other_entries() {
    let first = Fixture::new();
    let second = Fixture::new();
    let third = Fixture::new();
    let fourth = Fixture::new();
    let a = first.process();
    let b = second.process();
    let c = third.process();
    let d = fourth.process();
    let mut entries = [&a, &b, &c, &d].map(|p| Journal::prepare(p.target, Priority::Normal));
    entries[0].phase = Phase::Applied;
    entries[3].target.creation += 1;
    journal::save(&first.dir, &entries, false).unwrap();
    a.set_and_verify(Priority::AboveNormal).unwrap();
    b.set_and_verify(Priority::BelowNormal).unwrap();
    d.set_and_verify(Priority::BelowNormal).unwrap();

    let mut engine = first.engine();
    let error = engine.recover().unwrap_err();
    assert!(error.contains("2 из 4"));
    assert!(error.contains(&a.target.pid.to_string()));
    assert!(error.contains(&d.target.pid.to_string()));
    assert_eq!(
        engine.targets(),
        vec![a.target.pid, b.target.pid, c.target.pid]
    );
    assert_eq!(a.priority().unwrap(), Priority::AboveNormal);
    assert_eq!(b.priority().unwrap(), Priority::Normal);
    assert_eq!(c.priority().unwrap(), Priority::Normal);
    assert_eq!(d.priority().unwrap(), Priority::BelowNormal);
    assert_eq!(engine.pending_count(), 0);
    engine.recover().unwrap();
}

#[test]
fn failed_journal_cleanup_does_not_replay_completed_restores() {
    let first = Fixture::new();
    let second = Fixture::new();
    let a = first.process();
    let b = second.process();
    let mut engine = first.engine();
    engine.select_group(&[identity(&a), identity(&b)]).unwrap();
    engine.game().unwrap();

    let lock = fs::File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(first.dir.join("recovery.json"))
        .unwrap();
    assert!(engine.work().is_err());
    assert_eq!(engine.pending_count(), 2);
    assert!(engine.applied_identities().is_empty());
    assert_eq!(journal::load(&first.dir).unwrap().len(), 2);
    assert_eq!(a.priority().unwrap(), Priority::Normal);
    assert_eq!(b.priority().unwrap(), Priority::Normal);
    drop(lock);

    // The user is free to lower the priority after our first successful restore.
    b.set_and_verify(Priority::BelowNormal).unwrap();
    assert!(engine.game().is_err());
    engine.work().unwrap();
    assert_eq!(engine.pending_count(), 0);
    assert_eq!(b.priority().unwrap(), Priority::BelowNormal);
    assert!(journal::load(&first.dir).unwrap().is_empty());
}

#[test]
fn v1_recovery_remains_supported_after_upgrade() {
    let fixture = Fixture::new();
    let a = fixture.process();
    for phase in ["Prepared", "Applied"] {
        let old = serde_json::json!({
            "version": 1,
            "target": {"pid": a.target.pid, "creation": a.target.creation},
            "original": "Normal",
            "requested": "BelowNormal",
            "phase": phase
        });
        fs::write(fixture.dir.join("recovery.json"), old.to_string()).unwrap();
        a.set_and_verify(Priority::BelowNormal).unwrap();
        let mut engine = fixture.engine();
        engine.recover().unwrap();
        assert_eq!(a.priority().unwrap(), Priority::Normal);
        assert_eq!(engine.identities(), vec![identity(&a)]);
        assert_eq!(engine.pending_count(), 0);
    }
}

#[test]
fn failed_member_remains_on_disk_and_only_it_is_retried() {
    let first = Fixture::new();
    let second = Fixture::new();
    let a = first.process();
    let b = second.process();
    let mut engine = first.engine();
    engine.select_group(&[identity(&a), identity(&b)]).unwrap();
    engine.game().unwrap();

    // Simulate a transient access denial without changing a process ACL.
    let error = engine
        .work_with(|target| {
            if target == a.target {
                Err(format!("Нет доступа к PID {}.", target.pid))
            } else {
                Process::open(target.pid, true)
            }
        })
        .unwrap_err();
    assert!(error.contains("1 из 2") && error.contains(&a.target.pid.to_string()));
    assert_eq!(engine.pending_count(), 1);
    let remaining = journal::load(&first.dir).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].target, a.target);
    assert_eq!(a.priority().unwrap(), Priority::BelowNormal);
    assert_eq!(b.priority().unwrap(), Priority::Normal);
    drop(engine);

    b.set_and_verify(Priority::BelowNormal).unwrap();
    let mut restarted = first.engine();
    restarted.recover().unwrap();
    assert_eq!(restarted.identities(), vec![identity(&a)]);
    assert_eq!(restarted.pending_count(), 0);
    assert_eq!(a.priority().unwrap(), Priority::Normal);
    assert_eq!(b.priority().unwrap(), Priority::BelowNormal);
}

#[test]
fn duplicated_recovery_targets_are_rejected_before_any_write() {
    let fixture = Fixture::new();
    let process = fixture.process();
    let entry = Journal::prepare(process.target, Priority::Normal);
    journal::save(&fixture.dir, &[entry, entry], false).unwrap();
    process.set_and_verify(Priority::BelowNormal).unwrap();
    let path = fixture.dir.join("recovery.json");
    let saved = fs::read(&path).unwrap();
    assert!(fixture.engine().recover().is_err());
    assert_eq!(fs::read(path).unwrap(), saved);
    assert_eq!(process.priority().unwrap(), Priority::BelowNormal);
}

#[test]
fn followed_builds_are_temporary_and_recover_with_the_manual_group() {
    let first = Fixture::new();
    let second = Fixture::new();
    let a = first.process();
    let b = second.process();
    b.set_and_verify(Priority::AboveNormal).unwrap();
    let mut engine = first.engine();
    engine.select_group(&[identity(&a)]).unwrap();
    engine.game().unwrap();
    engine
        .follow(&[(b.target.pid, b.target.creation + 1)], &[])
        .unwrap();
    assert_eq!(b.priority().unwrap(), Priority::AboveNormal);
    engine.follow(&[identity(&b)], &[]).unwrap();
    engine.follow(&[identity(&b)], &[identity(&a)]).unwrap();
    assert_eq!(engine.identities(), [identity(&a)]);
    assert_eq!(engine.automatic(), [identity(&b)]);
    assert_eq!(b.priority().unwrap(), Priority::BelowNormal);
    assert_eq!(journal::load(&first.dir).unwrap().len(), 2);
    drop(engine);
    first.engine().recover().unwrap();
    assert_eq!(a.priority().unwrap(), Priority::Normal);
    assert_eq!(b.priority().unwrap(), Priority::AboveNormal);
}

#[test]
fn finished_builds_leave_the_journal_without_ending_the_group() {
    let first = Fixture::new();
    let second = Fixture::new();
    let mut engine = first.engine();
    let a = identity(&first.process());
    let b = identity(&second.process());
    engine.select_group(&[a]).unwrap();
    engine.game().unwrap();
    engine.follow(&[b], &[]).unwrap();
    drop(second);
    engine.follow(&[], &[b]).unwrap();
    assert!(engine.automatic().is_empty());
    assert_eq!(journal::load(&first.dir).unwrap().len(), 1);
    engine.work().unwrap();
    assert_eq!(engine.identities(), [a]);
}
