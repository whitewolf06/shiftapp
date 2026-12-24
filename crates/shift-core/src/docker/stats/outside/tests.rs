use super::*;
use crate::docker::{Choice, Mode};

fn sample() -> Container {
    Container {
        id: "a".repeat(64),
        name: "web".into(),
        started: "2026-12-15T11:32:00.100000001Z".into(),
        running: true,
        paused: false,
        nano: 2_000_000_000,
        quota: 0,
        period: 0,
    }
}

#[test]
fn late_start_is_not_an_implicit_instruction_to_pause() {
    let mut c = sample();
    let mut rules = Rules {
        since: Some("2026-12-15T11:32:00.100".into()),
        ..Default::default()
    };
    assert_eq!(rules.reason(&c), Some("unselected"));
    c.started = "2026-12-15T11:32:00.11Z".into();
    assert_eq!(rules.reason(&c), Some("late"));
    rules.all.enabled = true;
    rules.all.except.insert(c.name.clone());
    assert_eq!(rules.reason(&c), Some("docker_except"));
    c.paused = true;
    assert_eq!(rules.reason(&c), None);
    assert!(!later("2026-12-15T11:32:01+01:00", rules.since.as_deref()));
}

#[test]
fn limit_must_still_match_the_same_instance() {
    let mut c = sample();
    let choice = Choice {
        id: c.id.clone(),
        started: c.started.clone(),
        mode: Mode::Cpu,
        milli: 500,
    };
    let rules = Rules {
        changes: vec![Entry {
            original: c.clone(),
            choice,
        }],
        ..Default::default()
    };
    assert_eq!(rules.reason(&c), Some("docker_changed"));
    c.nano = 500_000_000;
    assert_eq!(rules.reason(&c), None);
    c.started = "2026-12-15T11:35:00Z".into();
    assert_eq!(rules.reason(&c), Some("restarted"));
}

#[test]
fn bounded_partial_report_does_not_call_docker_after_deadline() {
    let mut hot = Hot::default();
    let id = "b".repeat(64);
    for cpu in ["0.99", "3.25", ""] {
        hot.add(&id, "api", "web", cpu, "112");
    }
    assert_eq!(
        hot.report(&Rules::default(), Instant::now()),
        "bbbbbbbbbbbb~api~web~3.25~112~docker_unknown~0|partial"
    );
}
