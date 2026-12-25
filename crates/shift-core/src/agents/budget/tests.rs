use super::*;

fn request(owner: &str) -> Packet {
    Packet {
        owner: owner.into(),
        agent: "Codex".into(),
        command: Command::Request {
            task: Job {
                job: "build1".into(),
                project: "example".into(),
                operation: Operation::Build,
                workers: 4,
                ram_mib: 2048,
                adjustable: true,
            },
        },
    }
}
fn load() -> Option<Load> {
    Some(Load {
        cpu_percent: 20,
        cores: 10,
        free_mib: 8192,
    })
}

#[test]
fn rows_keep_the_request_time_independent_of_lease_and_refresh() {
    let mut b = Budget::default();
    let now = Instant::now();
    let task = request("a");
    b.handle(&task, load(), now).unwrap();
    let first = b.rows(now);
    assert!(first[0]["requested_at_ms"].as_u64().unwrap() > 0);
    let later = now + Duration::from_secs(61);
    b.handle(&task, load(), later).unwrap();
    b.game = true;
    b.handle(&request("b"), load(), later).unwrap();
    let rows = b.rows(later);
    assert_eq!(rows[0]["requested_at_ms"], first[0]["requested_at_ms"]);
    assert_ne!(rows[0]["lease_seconds"], first[0]["lease_seconds"]);
    assert_eq!(rows[1]["decision"], "defer");
    assert!(rows[1]["requested_at_ms"].as_u64().unwrap() > 0);
}

#[test]
fn ticket_is_single_use_hidden_and_rechecks_mode_and_pressure() {
    let mut b = Budget::default();
    let now = Instant::now();
    let task = request("a");
    let grant = b.handle(&task, load(), now).unwrap();
    let ticket = grant["ticket"].as_str().unwrap().to_string();
    assert!(!json!(b.rows(now)).to_string().contains(&ticket));
    let bind = Packet {
        command: Command::Bind { ticket },
        ..request("runner")
    };
    b.game = true;
    assert_eq!(b.handle(&bind, None, now), Err("game"));
    b.game = false;
    b.protect(true);
    assert_eq!(b.handle(&bind, None, now), Err("overload"));
    b.protect(false);
    assert!(b.handle(&bind, None, now).unwrap()["group"].is_string());
    assert_eq!(b.handle(&bind, None, now), Err("expired_or_unknown_ticket"));
    let replay = b.handle(&task, load(), now).unwrap();
    assert!(replay["ticket"].is_null());
    assert_eq!(replay["managed"], true);
    let other = b.handle(&request("b"), load(), now).unwrap();
    let expired = Packet {
        command: Command::Bind {
            ticket: other["ticket"].as_str().unwrap().into(),
        },
        ..request("runner")
    };
    assert_eq!(
        b.handle(&expired, None, now + LEASE),
        Err("expired_or_unknown_ticket")
    );
}

#[test]
fn reserves_once_limits_parallelism_and_only_releases_own_job() {
    let mut b = Budget::default();
    b.set_work_cpu_target(80);
    let now = Instant::now();
    for _ in 0..2 {
        let result = b.handle(&request("a"), load(), now).unwrap();
        assert_eq!(result["reserved_workers"], 4);
    }
    let result = b.handle(&request("b"), load(), now).unwrap();
    assert_eq!(result["decision"], "limit");
    assert_eq!(result["workers"], 2);
    assert_eq!(
        b.handle(&request("c"), load(), now).unwrap()["decision"],
        "defer"
    );
    let mut end = request("a");
    end.command = Command::Release {
        job: "build1".into(),
    };
    assert_eq!(b.handle(&end, None, now).unwrap()["released"], true);
    assert_eq!(b.handle(&end, None, now).unwrap()["released"], false);
    assert_eq!(b.reserved(), (2, 2048));
    assert_eq!(
        b.handle(&request("c"), load(), now).unwrap()["decision"],
        "allow"
    );
    assert!(b.rows(now + LEASE).is_empty());
    assert_eq!(
        b.handle(&request("d"), load(), now + LEASE).unwrap()["reserved_workers"],
        4
    );
}

#[test]
fn work_cpu_target_changes_admission_without_disabling_protection() {
    let mut budget = Budget::default();
    let now = Instant::now();
    let busy = load().map(|reading| Load {
        cpu_percent: 60,
        ..reading
    });
    assert_eq!(budget.work_cpu_target(), 100);
    assert_eq!(
        budget.handle(&request("first"), busy, now).unwrap()["decision"],
        "allow"
    );
    budget.clear();
    budget.set_work_cpu_target(77);
    let result = budget.handle(&request("second"), busy, now).unwrap();
    assert_eq!(result["decision"], "limit");
    assert_eq!(result["workers"], 1);
    budget.protect(true);
    assert_eq!(
        budget.handle(&request("third"), busy, now).unwrap()["reason"],
        "overload"
    );
}

#[test]
fn game_refuses_heavy_operations_and_only_allows_small_checks_with_headroom() {
    let now = Instant::now();
    let mut b = Budget {
        game: true,
        ..Default::default()
    };
    for op in [
        Operation::Build,
        Operation::Test,
        Operation::DockerStart,
        Operation::DockerBuild,
    ] {
        let mut r = request(&format!("{op:?}"));
        if let Command::Request { task } = &mut r.command {
            task.operation = op;
        }
        assert_eq!(b.handle(&r, load(), now).unwrap()["reason"], "game");
    }
    assert_eq!(b.reserved(), (0, 0));
    let mut light = request("agent");
    if let Command::Request { task } = &mut light.command {
        task.operation = Operation::Check;
        task.workers = 1;
        task.ram_mib = 512;
    }
    assert_eq!(b.handle(&light, load(), now).unwrap()["decision"], "allow");
    b.game = false;
    assert_eq!(
        b.handle(&request("Build"), load(), now).unwrap()["workers"],
        4
    );
    b.game = true;
    assert_eq!(
        b.handle(&request("Build"), load(), now).unwrap()["decision"],
        "defer"
    );
}

#[test]
fn malformed_conflicting_missing_and_insufficient_inputs_do_not_allocate() {
    let mut b = Budget::default();
    let now = Instant::now();
    assert!(b.handle(&request("../user"), load(), now).is_err());
    assert_eq!(
        b.handle(&request("a"), None, now).unwrap()["reason"],
        "unavailable"
    );
    let mut low = load().unwrap();
    low.free_mib = 4095;
    assert_eq!(
        b.handle(&request("a"), Some(low), now).unwrap()["reason"],
        "ram"
    );
    assert_eq!(b.reserved(), (0, 0));
    let mut duplicate = request("a");
    if let Command::Request { task } = &mut duplicate.command {
        task.workers = 3;
    }
    assert_eq!(b.handle(&duplicate, load(), now), Err("job_id_conflict"));
    for i in 0..100 {
        b.handle(&request(&format!("client{i}")), None, now)
            .unwrap();
    }
    assert_eq!(b.rows(now).len(), MAX_WAITING);
    assert!(b.rows(now + WAITING).is_empty());
}
