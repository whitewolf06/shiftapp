use shift_core::frame_bus::*;
use std::{process::Command, sync::atomic::Ordering::SeqCst, thread::sleep, time::Duration};

#[test]
fn sidecar_lifetime() {
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_shift-fps"));
    if !exe.with_file_name("PresentMon-2.6.1-x64.exe").is_file() {
        eprintln!("PresentMon not staged. Skipping the live probe.");
        return;
    }
    let id = ticks();
    let mapping = Mapping::new(id, true).unwrap();
    let bus = mapping.bus();
    bus.owner.store(1, SeqCst);
    let mut p = Command::new(env!("CARGO_BIN_EXE_shift-fps"))
        .arg(id.to_string())
        .spawn()
        .unwrap();
    for _ in 0..40 {
        if matches!(bus.status.load(SeqCst), DENIED | LIVE | FAILED) {
            break;
        }
        sleep(Duration::from_millis(100));
    }
    sleep(Duration::from_millis(1100));
    let status = bus.status.load(SeqCst);
    let mut count = 0;
    bus.drain(&mut 0, |_, _, _, _| count += 1);
    eprintln!("PresentMon state {status} (1 live, 2 permission needed), displayed {count}");
    bus.owner.store(0, SeqCst);
    for _ in 0..40 {
        if p.try_wait().unwrap().is_some() {
            break;
        }
        sleep(Duration::from_millis(100));
    }
    assert!(p.try_wait().unwrap().is_some_and(|s| s.success()));
    assert!(matches!(status, DENIED | LIVE));
}
