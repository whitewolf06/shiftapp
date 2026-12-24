use super::*;

fn target() -> Candidate {
    Candidate {
        pid: 25,
        creation: 12345,
        name: "node.exe".into(),
        parent_pid: 4242,
        cpu_percent: Some(0.0),
        working_set: Some(10),
        private_bytes: Some(20),
        eligible: true,
        cwd: None,
    }
}

#[test]
fn age_compares_filetime_ticks_and_rejects_future_processes() {
    let now = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(6 * 3600);
    assert_eq!(age_seconds(now, FILETIME_UNIX_EPOCH), Some(6 * 3600));
    assert_eq!(
        age_seconds(now, FILETIME_UNIX_EPOCH + 1),
        Some(6 * 3600 - 1)
    );
    assert_eq!(age_seconds(now, u64::MAX), None);
}

#[test]
fn requires_stable_ports_and_no_connections_in_both_snapshots() {
    let quiet = Network {
        ports: vec![5192],
        connections: 0,
    };
    let busy = Network {
        connections: 1,
        ..quiet.clone()
    };
    assert_eq!(quiet_ports(&quiet, &quiet), Some(&[5192u16][..]));
    assert!(quiet_ports(&busy, &quiet).is_none());
    assert!(quiet_ports(&quiet, &busy).is_none());
    assert!(quiet_ports(&Network::default(), &Network::default()).is_none());
    assert!(
        quiet_ports(
            &quiet,
            &Network {
                ports: vec![5193],
                connections: 0
            }
        )
        .is_none()
    );
}

#[test]
fn age_alone_is_not_enough_and_a_busy_process_is_excluded() {
    let mut t = target();
    let check = |item: &Candidate, age, orphan| {
        classify(item, "app", None, age, orphan, &[5192], MIN_AGE_SECONDS)
    };
    assert!(check(&t, MIN_AGE_SECONDS, false).is_none());
    assert!(check(&t, MIN_AGE_SECONDS - 1, true).is_none());
    assert!(check(&t, MIN_AGE_SECONDS, true).unwrap().orphan);
    t.private_bytes = Some(LARGE_BYTES);
    assert!(check(&t, MIN_AGE_SECONDS, false).unwrap().large_private);
    for cpu in [Some(1.01), None, Some(f64::NAN)] {
        t.cpu_percent = cpu;
        assert!(check(&t, MIN_AGE_SECONDS, true).is_none());
    }
    t.cpu_percent = Some(0.);
    t.name = "rustc.exe".into();
    assert!(check(&t, MIN_AGE_SECONDS, true).is_none());
}

#[test]
fn worktree_is_a_path_component_not_a_substring() {
    let root = Path::new(r"C:\dev\.Codex\worktrees\foo\demo");
    assert!(worktree(root));
    assert!(
        classify(
            &target(),
            "demo",
            Some(root),
            MIN_AGE_SECONDS,
            false,
            &[5192],
            MIN_AGE_SECONDS
        )
        .unwrap()
        .agent_worktree
    );
    assert!(!worktree(Path::new(r"C:\dev\not.codex\worktrees\foo\demo")));
    assert!(!worktree(Path::new(
        r"C:\dev\.codex\worktrees-backup\foo\demo"
    )));
}
