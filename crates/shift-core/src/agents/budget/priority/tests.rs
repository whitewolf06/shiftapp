use super::*;

fn queue(build: &mut Budget, slug: &str, now: Instant) -> (String, Signal) {
    let (owner, signal) = Signal::create().unwrap();
    let task = Job {
        project: "demo".into(),
        job: slug.into(),
        operation: Operation::Build,
        workers: 1,
        ram_mib: 1024,
        adjustable: false,
    };
    let packet = Packet {
        owner: owner.clone(),
        agent: "test".into(),
        command: Command::QueueBuild {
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
    let (second, _second_event) = queue(&mut budget, "second", now);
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
