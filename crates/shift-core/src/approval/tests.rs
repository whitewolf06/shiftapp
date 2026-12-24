use super::*;

/// Emulate a client arriving after a successful scan, just before the last TCP read.
pub(crate) fn rejects_late_client(item: &Finding) {
    let approval = decision(item.clone(), IDYES).unwrap();
    let error = verify(&approval.server, approval.at, || Ok(vec![item.clone()])).unwrap_err();
    assert!(error.contains("подключений"));
}

pub(crate) fn fixture() -> Finding {
    Finding {
        pid: 20,
        creation: 55,
        project: "dev".into(),
        root: Some(r"C:\work\dev".into()),
        parent_pid: 9,
        ports: vec![5192],
        age_seconds: 25000,
        cpu_percent: 0.0,
        private_bytes: Some(42),
        working_set: Some(30),
        orphan: true,
        agent_worktree: false,
        large_private: false,
    }
}

#[test]
fn default_is_no_and_only_explicit_yes_can_create_an_approval() {
    assert!(DIALOG_STYLE.contains(MB_DEFBUTTON2));
    assert!(DIALOG_STYLE.contains(MB_YESNOCANCEL));
    for answer in [IDNO, IDCANCEL, IDOK, MESSAGEBOX_RESULT(0)] {
        assert!(decision(fixture(), answer).is_none());
    }
    let mut unknown = fixture();
    unknown.root = None;
    assert!(decision(unknown, IDYES).is_none());
    assert_eq!(decision(fixture(), IDYES).unwrap().server.pid, 20);
}

#[test]
fn changed_or_missing_candidate_always_needs_a_new_decision() {
    let item = fixture();
    assert!(unchanged(&item, &item));
    for different in [
        Finding {
            pid: 21,
            ..fixture()
        },
        Finding {
            creation: 56,
            ..fixture()
        },
        Finding {
            root: Some(r"C:\other\dev".into()),
            ..fixture()
        },
        Finding {
            parent_pid: 21,
            ..fixture()
        },
        Finding {
            ports: vec![1000],
            ..fixture()
        },
        Finding {
            orphan: false,
            ..fixture()
        },
        Finding {
            large_private: true,
            ..fixture()
        },
    ] {
        assert!(!unchanged(&item, &different));
        assert!(verify(&item, Instant::now(), || Ok(vec![different])).is_err());
    }
    assert!(verify(&item, Instant::now(), || Ok(Vec::new())).is_err());
    assert!(verify(&item, Instant::now(), || Err("no snapshot".into())).is_err());
    let expired = Instant::now() - EXPIRY - Duration::from_secs(1);
    assert!(verify(&item, expired, || panic!("must expire before recheck")).is_err());
}
