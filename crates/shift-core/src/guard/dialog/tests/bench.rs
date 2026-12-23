//! Compare both native paths in the same release test executable.
//! Paint an invisible client area, including all buttons, with WM_PRINT.
use super::*;
use std::{cell::Cell, fs, path::PathBuf};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};

#[derive(Clone, Copy)]
struct Trial {
    start: Instant,
    kind: &'static str,
    capture: bool,
}
#[derive(Clone, Copy)]
struct Sample {
    ms: f64,
    working_set: usize,
    size: (i32, i32),
}

thread_local! {
    static TRIAL:Cell<Option<Trial>>=const{Cell::new(None)};
    static RESULT:Cell<Option<Sample>>=const{Cell::new(None)};
    static WAIT:Cell<Option<(Instant,u64)>>=const{Cell::new(None)};
}

pub(super) fn waiting() -> bool {
    WAIT.get().is_some()
}

fn thread_ticks() -> u64 {
    let [mut born, mut end, mut sys, mut user] = [FILETIME::default(); 4];
    let ticks = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    // SAFETY: each output is separate and the pseudo handle belongs to this thread.
    unsafe {
        GetThreadTimes(GetCurrentThread(), &mut born, &mut end, &mut sys, &mut user).unwrap();
    }
    ticks(sys) + ticks(user)
}

fn measure_wait() {
    thread::spawn(|| {
        TRIAL.set(Some(Trial {
            start: Instant::now(),
            kind: "wait",
            capture: false,
        }));
        let choice = dialog(&example(true), Some(false), || {
            WAIT.get()
                .is_none_or(|(at, _)| at.elapsed() < Duration::from_secs(5))
        });
        let (start, cpu) = WAIT.get().unwrap();
        assert!(choice.is_none());
        println!(
            "wait={:.2}s dialog_thread_cpu={:.3}ms",
            start.elapsed().as_secs_f64(),
            (thread_ticks() - cpu) as f64 / 10000.
        );
    })
    .join()
    .unwrap();
}

fn memory() -> usize {
    let mut info = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: only sample the current process, with a complete counters buffer.
    unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut info,
            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .unwrap();
    }
    info.WorkingSetSize
}

fn gdi() -> u32 {
    // SAFETY: no ownership transfer for the pseudo handle.
    unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) }
}

pub(super) fn paint(h: HWND) {
    let Some(trial) = TRIAL.take() else { return };
    let working_set = memory();
    crate::popup::relief::capture(h, |w, h, pixels| {
        RESULT.set(Some(Sample {
            ms: trial.start.elapsed().as_secs_f64() * 1000.,
            working_set,
            size: (w, h),
        }));
        assert!(pixels.iter().any(|p| *p != pixels[0]));
        if trial.capture {
            let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/dialog");
            fs::create_dir_all(&dir).unwrap();
            let mut data = Vec::with_capacity(pixels.len() * 4 + 8);
            data.extend_from_slice(&w.to_le_bytes());
            data.extend_from_slice(&h.to_le_bytes());
            for pixel in pixels {
                data.extend_from_slice(&pixel.to_le_bytes())
            }
            fs::write(dir.join(format!("{}.bgra", trial.kind)), data).unwrap();
        }
    });
    if trial.kind == "wait" {
        WAIT.set(Some((Instant::now(), thread_ticks())));
    }
}

#[test]
#[ignore = "isolated WM_PRINT benchmark, run alone in release mode"]
fn compare_native_dialogs() {
    let run = |kind: &'static str, light: Option<bool>, ask: bool, capture: bool| {
        let mut row = example(ask);
        if kind == "limited" {
            row.limited = 2;
            row.game = true;
        }
        let start = Instant::now();
        thread::spawn(move || {
            TRIAL.set(Some(Trial {
                kind,
                start,
                capture,
            }));
            assert_eq!(dialog(&row, light, || true), Some(ready_key(ask)));
            RESULT.take().unwrap()
        })
        .join()
        .unwrap()
    };
    for (kind, light, ask) in [
        ("system", None, false),
        ("manual", Some(false), false),
        ("ask", Some(true), true),
        ("limited", Some(false), false),
    ] {
        let first = run(kind, light, ask, true);
        if kind != "system" {
            assert!(
                first.size.0 * 10 > first.size.1 * 15 && first.size.0 * 10 < first.size.1 * 17,
                "system fallback instead of theme"
            );
        }
        let before = gdi();
        let mut times = vec![];
        let mut deltas = vec![];
        for _ in 0..24 {
            let mem = memory();
            let sample = run(kind, light, ask, false);
            times.push(sample.ms);
            deltas.push(sample.working_set as i64 - mem as i64);
        }
        times.sort_by(f64::total_cmp);
        deltas.sort();
        let after = gdi();
        println!(
            "{kind} {:?} first={:.2}ms median={:.2}ms p95={:.2}ms median_ws_delta={:.1} KiB GDI={before}->{after}",
            first.size,
            first.ms,
            (times[11] + times[12]) / 2.,
            times[22],
            (deltas[11] + deltas[12]) as f64 / 2048.
        );
        assert!(after <= before + 1);
    }
    measure_wait();
}
