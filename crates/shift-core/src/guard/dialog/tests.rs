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
        feedback: None,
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
const ESCAPE_KEY: i32 = -1;
const WINDOW_CLOSE: i32 = -2;

pub(super) fn ready(h: HWND, ask: bool) -> Option<()> {
    bench::paint(h);
    if bench::waiting() {
        return Some(());
    }
    // SAFETY: only activate the requested control on our own hidden window.
    unsafe {
        let id = CLICK.take().unwrap_or_else(|| ready_key(ask));
        if id == ESCAPE_KEY || id == WINDOW_CLOSE {
            let msg = if id == ESCAPE_KEY {
                WM_KEYDOWN
            } else {
                WM_CLOSE
            };
            return PostMessageW(Some(h), msg, WPARAM(0x1b), LPARAM(0)).ok();
        }
        let button = GetDlgItem(Some(h), id).ok()?;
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

#[test]
fn manual_prompt_opens_without_reset_and_reports_without_throttling() {
    for light in [None, Some(false), Some(true)] {
        let view = Dashboard::default();
        let row = view.manual_prompt();
        assert!(view.guard_events().is_empty());
        assert_eq!(view.active_incident(), None);
        let event = row.clone();
        let choice = thread::spawn(move || {
            CLICK.set(Some(REPORT_LAG));
            dialog(&event, light, || true)
        })
        .join()
        .unwrap();
        assert_eq!(choice, Some(REPORT_LAG));
        apply_prompt(&view, 0, row, choice);
        let recorded = view.guard_events().pop_front().unwrap();
        assert_eq!(recorded.outcome, Outcome::Reported);
        assert_eq!(recorded.limited, 0);
        assert!(view.lag_feedback(recorded.at_ms).is_some());
        assert_eq!(view.active_incident(), None);
    }
}

#[test]
fn only_confirming_the_manual_prompt_activates_the_reset() {
    let view = Dashboard::default();
    for button in [Some(DECLINE), Some(CLOSE), None] {
        apply_prompt(&view, 0, view.manual_prompt(), button);
        assert!(view.guard_events().is_empty());
        assert_eq!(view.active_incident(), None);
    }
    let event = view.manual_prompt();
    let choice = thread::spawn(move || dialog(&event, Some(false), || true))
        .join()
        .unwrap();
    assert_eq!(choice, Some(ACCEPT));
    apply_prompt(&view, 0, view.manual_prompt(), choice);
    assert_eq!(view.active_incident().unwrap().1, Stage::Limited);
    let active = view.active_incident();
    apply_prompt(&view, 0, view.manual_prompt(), Some(REPORT_LAG));
    assert_eq!(view.active_incident(), active);
    assert_eq!(view.guard_events()[1].outcome, Outcome::Reported);
}

#[test]
fn manual_cancel_from_real_dialog_ends_the_episode_and_unblocks_admission() {
    for light in [None, Some(false), Some(true)] {
        for id in [RELEASE, ESCAPE_KEY, WINDOW_CLOSE, CLOSE] {
            if id == CLOSE && (light.is_none() || crate::popup::high_contrast()) {
                continue;
            }
            let view = Dashboard::default();
            assert!(view.reset_load().is_none());
            let row = view.guard_events().pop_front().unwrap();
            let event = row.clone();
            let choice = thread::spawn(move || {
                CLICK.set(Some(id));
                dialog(&event, light, || true)
            })
            .join()
            .unwrap();
            assert_eq!(choice, Some(if id == RELEASE { RELEASE } else { CLOSE }));
            assert!(apply_choice(&view, &row, choice));
            assert_eq!(view.active_incident(), None);
            let final_row = view.guard_events().pop_front().unwrap();
            assert_eq!(final_row.outcome, Outcome::Released);
            assert!(final_row.end_ms.is_some());
            assert!(!apply_choice(&view, &row, choice));
            assert!(view.reset_load().is_none());
            assert!(!apply_choice(&view, &row, choice));
            assert_ne!(view.active_incident().unwrap().0, row.at_ms);
        }
    }
}

#[test]
fn repeat_reuses_visible_window_and_reopens_hidden_window_for_the_same_event() {
    let view = Dashboard::default();
    let mut dialogs = Dialogs::default();
    assert!(view.reset_load().is_none());
    let row = view.guard_events().pop_front().unwrap();
    let visible = dialogs.presentation(&row).unwrap();
    let repeat = view.reset_load().unwrap();
    assert_eq!(repeat.at_ms, row.at_ms);
    assert!(dialogs.presentation(&repeat).is_none());
    assert!(visible.load(Ordering::Acquire));
    drop(visible);
    assert!(!apply_choice(&view, &row, None));
    assert!(!apply_choice(&view, &row, Some(ACCEPT)));
    let reopened = view.reset_load().unwrap();
    assert!(dialogs.presentation(&reopened).is_some());
    assert_eq!(reopened.at_ms, row.at_ms);
    assert_eq!(view.guard_events().len(), 1);
    assert!(apply_choice(&view, &row, Some(RELEASE)));
}

#[test]
fn automatic_notification_close_does_not_release_protection() {
    let view = Dashboard::default();
    let stressed = example(true).sample;
    for n in 1..=3 {
        view.guard_update(stressed, n * 2000);
    }
    let row = view.guard_events().pop_front().unwrap();
    assert_eq!(row.cause, Cause::Combined);
    assert!(!apply_choice(&view, &row, Some(CLOSE)));
    assert!(view.active_incident().is_some());
    assert!(apply_choice(&view, &row, Some(RELEASE)));
}
