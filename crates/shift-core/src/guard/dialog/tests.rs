use super::super::{
    history::Outcome,
    pressure::{Cause, Disk, Sample},
};
use super::*;
mod bench;

fn example(ask: bool) -> Incident {
    Incident {
        stage: if ask { Stage::Pending } else { Stage::Limited },
        cause: if ask { Cause::Combined } else { Cause::Manual },
        at_ms: 42,
        game: ask,
        signals: [true, false, true, false],
        limited: 0,
        failed: 0,
        end_ms: None,
        outcome: Outcome::Active,
        trace: vec![],
        sample: Sample {
            cpu: Some(97),
            free_mib: Some(6012),
            lag_ms: Some(120),
            disk: Some(Disk {
                busy: 98,
                queue: 3.1,
                read_ms: Some(64.),
                write_ms: None,
            }),
        },
    }
}

fn ready_key(ask: bool) -> i32 {
    if ask { ACCEPT } else { RELEASE }
}

thread_local! {
    static CLICK: std::cell::Cell<Option<i32>>=const{std::cell::Cell::new(None)};
}

pub(super) fn ready(h: HWND, ask: bool) -> Option<()> {
    bench::paint(h);
    if bench::waiting() {
        return Some(());
    }
    // SAFETY: only activate the requested control on our own hidden window.
    unsafe {
        let button = GetDlgItem(Some(h), CLICK.take().unwrap_or_else(|| ready_key(ask))).ok()?;
        SendMessageW(button, BM_CLICK, None, None);
    }
    Some(())
}

#[test]
fn hidden_window_routes_confirmation_and_release_to_its_own_thread() {
    for light in [None, Some(false), Some(true)] {
        for ask in [true, false] {
            let result = thread::spawn(move || dialog(&example(ask), light, || true))
                .join()
                .unwrap();
            assert_eq!(result, Some(ready_key(ask)));
        }
    }
    assert_eq!(dialog(&example(false), Some(true), || false), None);
}

#[test]
fn close_decline_and_diagnostics_have_independent_commands() {
    if crate::popup::high_contrast() {
        return;
    }
    for (ask, id) in [
        (true, DECLINE),
        (true, CLOSE),
        (false, CLOSE),
        (false, ACCEPT),
    ] {
        let result = thread::spawn(move || {
            CLICK.set(Some(id));
            dialog(&example(ask), Some(false), || true)
        })
        .join()
        .unwrap();
        assert_eq!(result, Some(id));
    }
}

#[test]
fn missing_sensors_and_failed_groups_are_explicit() {
    let mut row = example(false);
    row.failed = 1;
    row.sample = Sample::default();
    let card = card::describe(&row, false);
    assert!(card.lines[0].contains("Ошибок — 1"));
    assert_eq!(card.metrics, ["—"; 4]);
}
