use super::*;

fn queue(build: &mut Budget, slug: &str, now: Instant) -> (String, Signal) {
    enqueue(build, slug, Operation::Build, now)
}

fn enqueue(build: &mut Budget, slug: &str, operation: Operation, now: Instant) -> (String, Signal) {
    let (owner, signal) = Signal::create().unwrap();
    let task = Job {
        project: "demo".into(),
        job: slug.into(),
        operation,
        workers: 1,
        ram_mib: 1024,
        adjustable: false,
    };
    let packet = Packet {
        owner: owner.clone(),
        agent: "test".into(),
        command: Command::Enqueue {
            task,
            pid: std::process::id(),
        },
    };
    build.handle(&packet, None, now).unwrap();
    (owner, signal)
}

fn load(cpu_percent: u32, free_mib: u64) -> Option<Load> {
    Some(Load {
        cpu_percent,
        free_mib,
        cores: 8,
    })
}

#[test]
fn priority_waits_for_memory_then_runs_in_fifo_order_once() {
    let now = Instant::now();
    let mut budget = Budget::default();
    let (first, _first_event) = queue(&mut budget, "first", now);
    let (second, _second_event) = enqueue(&mut budget, "second", Operation::Test, now);
    budget.tick_priority(load(20, 2500), now);
    assert_eq!(budget.priority[0].reason, "ram");
    assert_eq!(budget.reserved(), (0, 0));
    let request = Packet {
        owner: "background".into(),
        agent: "test".into(),
        command: Command::Request {
            task: Job {
                job: "background".into(),
                ..budget.priority[0].task.clone()
            },
        },
    };
    assert_eq!(
        budget.handle(&request, load(20, 2500), now).unwrap()["reason"],
        "priority"
    );
    budget.tick_priority(load(20, 5000), now);
    assert_eq!(budget.reserved(), (1, 1024));
    assert_eq!(budget.claim_priority(&second).unwrap()["wait"], true);
    assert_eq!(budget.claim_priority(&first).unwrap()["workers"], 1);
    assert_eq!(budget.claim_priority(&first).unwrap_err(), "running");
    let first_id = budget.priority[0].id.clone();
    assert!(!budget.cancel_priority(&first_id));
    budget.complete_priority(&first, true).unwrap();
    budget.tick_priority(load(20, 5000), now);
    assert_eq!(budget.claim_priority(&second).unwrap()["workers"], 1);
    assert_eq!(budget.priority_rows()[1]["phase"], "done");
    assert_eq!(budget.priority_rows()[0]["operation"], "test");
    assert_eq!(budget.priority_rows()[0]["managed"], false);
    assert!(
        budget.priority_rows()[0]["requested_at_ms"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(budget.take_queue_result().unwrap().contains("Сборка"));
    budget.complete_priority(&second, false).unwrap();
    assert_eq!(budget.reserved(), (0, 0));
    assert_eq!(
        budget.take_queue_result().unwrap(),
        "Тесты · demo · second\nОшибка выполнения"
    );
    assert!(budget.complete_priority(&second, true).is_err());
    assert!(budget.take_queue_result().is_none());
}

#[test]
fn priority_results_use_completion_order_and_disconnect_is_not_a_cancellation() {
    let now = Instant::now();
    let mut budget = Budget::default();
    let (first, _a) = enqueue(&mut budget, "first", Operation::Test, now);
    let (_second, _b) = queue(&mut budget, "second", now);
    budget.tick_priority(load(10, 8192), now);
    budget.claim_priority(&first).unwrap();
    let id = budget.priority[1].id.clone();
    assert!(budget.cancel_priority(&id));
    budget.complete_priority(&first, true).unwrap();
    assert_eq!(budget.priority_rows()[0]["job"], "first");
    assert!(budget.take_queue_result().unwrap().contains("second"));
    assert!(budget.take_queue_result().unwrap().contains("first"));
    let (third, _c) = enqueue(&mut budget, "third", Operation::Test, now);
    budget.tick_priority(load(10, 8192), now);
    budget.claim_priority(&third).unwrap();
    budget.clear();
    assert_eq!(budget.priority_rows()[0]["reason"], "detached");
    assert!(budget.take_queue_result().is_none());
}

#[test]
fn priority_test_expires_once_and_releases_the_reservation() {
    let now = Instant::now();
    let mut budget = Budget::default();
    let (send, recv) = std::sync::mpsc::channel();
    budget.on_queue_result(move || send.send(()).unwrap());
    let (owner, _signal) = enqueue(&mut budget, "expired", Operation::Test, now);
    budget.tick_priority(load(10, 8192), now);
    assert_eq!(budget.reserved(), (1, 1024));
    budget.tick_priority(None, now + LEASE);
    budget.tick_priority(None, now + LEASE);
    assert_eq!(budget.claim_priority(&owner).unwrap_err(), "wait_expired");
    assert_eq!(budget.reserved(), (0, 0));
    assert_eq!(recv.try_iter().count(), 1);
    assert!(
        budget
            .take_queue_result()
            .unwrap()
            .contains("Время ожидания истекло")
    );
    assert!(budget.take_queue_result().is_none());
}

#[test]
fn priority_refuses_containers_and_adjustable_tests() {
    let mut budget = Budget::default();
    for (operation, adjustable) in [
        (Operation::DockerBuild, false),
        (Operation::DockerStart, false),
        (Operation::Check, false),
        (Operation::Test, true),
    ] {
        let task = Job {
            project: "demo".into(),
            job: "x".into(),
            operation,
            workers: 1,
            ram_mib: 128,
            adjustable,
        };
        let packet = Packet {
            owner: "runner".into(),
            agent: "fixture".into(),
            command: Command::Enqueue {
                task,
                pid: std::process::id(),
            },
        };
        assert_eq!(
            budget.handle(&packet, None, Instant::now()),
            Err("invalid_priority_job")
        );
    }
    assert!(budget.priority_rows().is_empty());
}

#[test]
fn priority_cancel_and_mode_change_remove_unclaimed_reservations() {
    let now = Instant::now();
    let mut budget = Budget::default();
    let (owner, _event) = queue(&mut budget, "one", now);
    budget.tick_priority(load(20, 5000), now);
    budget.game = true;
    assert_eq!(budget.claim_priority(&owner).unwrap()["wait"], true);
    assert_eq!(budget.reserved(), (0, 0));
    budget.tick_priority(load(20, 5000), now);
    assert_eq!(budget.priority_rows()[0]["reason"], "game");
    budget.game = false;
    budget.tick_priority(load(20, 5000), now);
    let id = budget.priority[0].id.clone();
    assert!(budget.cancel_priority(&id));
    assert_eq!(budget.claim_priority(&owner).unwrap_err(), "cancelled");
    assert_eq!(budget.reserved(), (0, 0));
    assert!(!budget.priority_pending());
}
