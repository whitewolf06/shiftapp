mod relief;
use super::{pressure::*, *};
use shift_core::agents::{Budget, Command, Job, Load, Operation, Packet};
use std::time::Instant;
use std::{thread, time::Duration};

fn ok() -> Sample {
    Sample {
        cpu: Some(26),
        lag_ms: Some(0),
        free_mib: Some(8100),
        disk: Some(Disk {
            busy: 12,
            queue: 0.1,
            read_ms: Some(0.8),
            write_ms: Some(1.),
        }),
    }
}

fn slow() -> Sample {
    let mut s = ok();
    let d = s.disk.as_mut().unwrap();
    d.queue = 1.1;
    d.write_ms = Some(80.);
    s
}

#[test]
fn spike_idle_busy_and_delayed_recovery() {
    let mut d = Detector::default();
    let mut busy = ok();
    busy.disk.as_mut().unwrap().busy = 100;
    for s in [slow(), slow(), busy, busy, busy, slow(), slow()] {
        assert_eq!(d.observe(s), None);
    }
    assert_eq!(d.observe(slow()), Some(Change::Start(Cause::Disk)));
    for s in [ok(), ok(), ok(), ok(), slow(), ok(), ok(), ok(), ok()] {
        assert_eq!(d.observe(s), None);
    }
    assert_eq!(d.observe(ok()), Some(Change::End));
}

#[test]
fn cpu_ram_and_missing_sensor() {
    for (sample, cause) in [
        (
            Sample {
                cpu: Some(97),
                ..ok()
            },
            Cause::Cpu,
        ),
        (
            Sample {
                free_mib: Some(500),
                ..ok()
            },
            Cause::Ram,
        ),
        (slow(), Cause::Disk),
    ] {
        let mut detector = Detector::default();
        detector.observe(sample);
        detector.observe(sample);
        assert_eq!(detector.observe(sample), Some(Change::Start(cause)));
        for _ in 0..9 {
            assert_eq!(detector.observe(Sample::default()), None);
        }
        assert_eq!(detector.observe(Sample::default()), Some(Change::Lost));
    }
}

fn request() -> Packet {
    Packet {
        owner: "isolated".into(),
        agent: "local".into(),
        command: Command::Request {
            task: Job {
                operation: Operation::Build,
                job: "build".into(),
                project: "example".into(),
                ram_mib: 500,
                workers: 1,
                adjustable: true,
            },
        },
    }
}

#[test]
fn both_modes_block_new_jobs_during_incident_and_keep_game_after_recovery() {
    let load = Some(Load {
        cpu_percent: 15,
        free_mib: 8192,
        cores: 8,
    });
    for game in [false, true] {
        let mut guard = Guard::default();
        let mut budget = Budget::default();
        budget.game = game;
        for _ in 0..3 {
            guard.update(slow(), &mut budget, 1);
        }
        assert!(guard.notice.take().is_some());
        assert!(!guard.update(slow(), &mut budget, 4));
        assert!(guard.notice.is_none());
        let result = budget.handle(&request(), load, Instant::now()).unwrap();
        assert_eq!(result["reason"], "overload");
        assert_eq!(result["reserved_workers"], 0);
        for _ in 0..5 {
            guard.update(ok(), &mut budget, 11);
        }
        let result = budget.handle(&request(), load, Instant::now()).unwrap();
        assert_eq!(result["reason"], if game { "game" } else { "fits" });
        assert_eq!(guard.rows.len(), 1);
        assert_eq!(guard.rows[0].end_ms, Some(11));
    }
}

#[test]
fn only_last_incidents_persist_and_a_restart_is_not_a_recovery() {
    let dir = std::env::temp_dir().join(shift_core::agents::channel::identifier().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let (mut guard, mut b) = (Guard::default(), Budget::default());
    for i in 0..40 {
        for _ in 0..5 {
            guard.update(ok(), &mut b, i);
        }
        for _ in 0..3 {
            guard.update(slow(), &mut b, i);
        }
    }
    history::write(&dir, &guard.rows).unwrap();
    history::write(&dir, &guard.rows).unwrap();
    let saved = history::read(&dir).unwrap();
    assert_eq!(saved.len(), 32);
    assert_eq!(saved[0].outcome, Outcome::Interrupted);
    assert_eq!(saved[1].outcome, Outcome::Recovered);
    assert_eq!(saved.back().unwrap().at_ms, 8);
    std::fs::remove_file(dir.join("guard-v2.json")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
#[ignore = "Read two real C: samples without generating any I/O"]
fn drive_c_available() {
    let disk = disk::Query::open().expect("LogicalDisk(C:)");
    thread::sleep(Duration::from_secs(2));
    let s = disk.read().unwrap();
    eprintln!("C: {s:?}");
    assert!(s.busy <= 100 && s.queue >= 0.);
}
