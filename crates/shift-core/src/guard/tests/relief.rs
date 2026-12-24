use super::*;

fn stressed() -> Sample {
    Sample {
        cpu: Some(92),
        lag_ms: Some(480),
        ..ok()
    }
}
fn tick(g: &mut Guard, b: &mut Budget, s: Sample, n: u64) {
    for i in 1..=n {
        g.update(s, b, i * 2000);
    }
}

#[test]
fn cpu_alone_never_caps_and_a_second_signal_escalates() {
    let (mut g, mut b) = (Guard::default(), Budget::default());
    let cpu = Sample {
        cpu: Some(100),
        ..ok()
    };
    tick(&mut g, &mut b, cpu, 12);
    assert_eq!(g.stage(), Some(Stage::Watch));
    assert_eq!(g.rows.len(), 1);
    tick(&mut g, &mut b, stressed(), 2);
    assert_eq!(g.stage(), Some(Stage::Watch));
    g.update(stressed(), &mut b, 30_000);
    assert_eq!(g.rows[1].outcome, Outcome::Escalated);
    assert_eq!(g.stage(), Some(Stage::Gentle));
    tick(&mut g, &mut b, stressed(), 2);
    assert_eq!(g.stage(), Some(Stage::Limited));
    tick(&mut g, &mut b, ok(), 5);
    assert_eq!(g.stage(), None);
    assert_eq!(g.rows[0].outcome, Outcome::Recovered);
}

#[test]
fn two_signals_must_coincide_and_game_has_its_own_threshold() {
    let (mut g, mut b) = (Guard::default(), Budget::default());
    let high = Sample {
        cpu: Some(89),
        lag_ms: Some(260),
        ..ok()
    };
    tick(&mut g, &mut b, high, 10);
    assert!(g.stage().is_none());
    b.game = true;
    tick(&mut g, &mut b, high, 2);
    assert_eq!(g.stage(), Some(Stage::Gentle));
    assert_eq!(g.rows[0].signals, [true, false, false, true]);
    g.release(&mut b, 8000);
    for i in 0..10 {
        let s = if i % 2 == 0 {
            Sample {
                cpu: Some(99),
                ..ok()
            }
        } else {
            slow()
        };
        g.update(s, &mut b, i * 2000);
    }
    assert_eq!(g.stage(), None);
    let stalled = Sample {
        free_mib: Some(600),
        ..slow()
    };
    tick(&mut g, &mut b, stalled, 2);
    assert_eq!(g.stage(), Some(Stage::Limited));
    assert_eq!(g.rows[0].signals, [false, true, true, false]);
}

#[test]
fn ask_once_no_stale_answers_and_manual_override_works_with_automatic_off() {
    let (mut g, mut b) = (Guard::default(), Budget::default());
    g.settings.mode = Mode::Ask;
    tick(&mut g, &mut b, stressed(), 3);
    let first = g.rows[0].at_ms;
    assert_eq!(g.stage(), Some(Stage::Pending));
    assert!(!g.decide(&mut b, first + 1, true));
    assert!(g.decide(&mut b, first, false));
    tick(&mut g, &mut b, stressed(), 5);
    assert_eq!(g.stage(), Some(Stage::Skipped));
    assert!(!g.decide(&mut b, first, true));
    tick(&mut g, &mut b, ok(), 5);
    tick(&mut g, &mut b, stressed(), 3);
    let id = g.rows[0].at_ms;
    assert!(g.decide(&mut b, id, true));
    assert_eq!(g.stage(), Some(Stage::Limited));
    g.configure(
        Settings {
            mode: Mode::Off,
            ..Settings::default()
        },
        &mut b,
    );
    tick(&mut g, &mut b, stressed(), 6);
    assert_eq!(g.stage(), None);
    g.manual(&mut b, 45_000);
    g.manual(&mut b, 45_005);
    assert!(!g.decide(&mut b, id, false));
    assert_eq!(g.rows.len(), 3);
    assert_eq!(g.stage(), Some(Stage::Limited));
    assert_eq!(g.rows[0].cause, Cause::Manual);
    assert_eq!(
        b.handle(&request(), None, Instant::now()).unwrap()["reason"],
        "overload"
    );
    tick(&mut g, &mut b, ok(), 5);
    assert_eq!(g.stage(), None);
}

#[test]
fn bounded_before_and_after_trace_survives_recovery_but_not_in_mcp_payload() {
    let (mut g, mut b) = (Guard::default(), Budget::default());
    tick(&mut g, &mut b, ok(), 9);
    g.manual(&mut b, 19_000);
    for i in 10..20 {
        g.update(ok(), &mut b, i * 2000);
    }
    let trace = &g.rows[0].trace;
    assert_eq!(trace.len(), 13);
    assert_eq!(
        (trace[0].at_ms, trace[6].at_ms, trace[12].at_ms),
        (8000, 19000, 30000)
    );
    let summary = g.snapshot(2);
    assert_eq!(summary["incidents"][0]["points"], 13);
    assert!(summary["incidents"][0].get("trace").is_none());
    g.configure(
        Settings {
            telemetry: false,
            ..g.settings
        },
        &mut b,
    );
    assert!(g.before.is_empty());
    g.manual(&mut b, 44000);
    assert!(g.rows[0].trace.is_empty());
    assert!(g.snapshot(2).to_string().len() < 3000);
}

#[test]
fn settings_are_strict() {
    assert!(
        serde_json::from_str::<Settings>(r#"{"mode":"kill","hotkey":true,"telemetry":true}"#)
            .is_err()
    );
}

#[test]
fn manual_release_clears_pressure_and_repeat_does_not_restart_recovery() {
    let (mut g, mut b) = (Guard::default(), Budget::default());
    assert!(g.manual(&mut b, 1).is_none());
    tick(&mut g, &mut b, ok(), 4);
    assert_eq!(g.manual(&mut b, 8100).unwrap().at_ms, 1);
    assert_eq!(g.rows.len(), 1);
    g.update(ok(), &mut b, 10_000);
    assert_eq!(g.rows[0].outcome, Outcome::Recovered);
    g.manual(&mut b, 11000);
    assert_eq!(
        b.handle(&request(), None, Instant::now()).unwrap()["reason"],
        "overload"
    );
    g.release(&mut b, 12000);
    assert_eq!(g.rows[0].outcome, Outcome::Released);
    assert_ne!(
        b.handle(&request(), None, Instant::now()).unwrap()["reason"],
        "overload"
    );
}
