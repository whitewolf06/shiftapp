use super::*;

pub(super) fn row() -> Container {
    Container {
        id: "a".repeat(64),
        name: "worker".into(),
        started: "run".into(),
        running: true,
        paused: false,
        nano: 0,
        quota: 0,
        period: 0,
    }
}

pub(super) fn samples(at: Instant, total: u64, used: u64) -> Samples {
    let data = serde_json::json!({
        "id": row().id,
        "cpu_stats": {
            "online_cpus": 8, "system_cpu_usage": total,
            "cpu_usage": { "total_usage": used }
        },
        "memory_stats": { "usage": 900, "stats": { "total_inactive_file": 120, "inactive_file": 30 } }
    });
    let sample = parse(&row().id, data.to_string().as_bytes()).unwrap();
    HashMap::from([(row().id, (sample, at))])
}

#[test]
fn cpu_is_relative_to_one_core_even_when_the_vm_is_limited() {
    let mut monitor = Monitor::default();
    let list = [row()];
    let start = Instant::now();
    let first = monitor.combine(&list, samples(start, 100, 0));
    assert_eq!(first[0].cpu, None);
    assert_eq!(first[0].ram, Some(780));
    let next = monitor.combine(&list, samples(start + Duration::from_secs(2), 900, 150));
    assert_eq!(next[0].cpu, Some(150.0));
    let idle = monitor.combine(&list, samples(start + Duration::from_secs(4), 1700, 150));
    assert_eq!(idle[0].cpu, Some(0.0));
}

#[test]
fn invalid_or_missed_intervals_never_reuse_previous_values() {
    let mut monitor = Monitor::default();
    let mut list = [row()];
    let t = |s| Instant::now() + Duration::from_secs(s);
    monitor.combine(&list, samples(t(0), 100, 30));
    for (sec, system, used) in [(2, 150, 5), (4, 150, 60), (12, 200, 65)] {
        assert_eq!(
            monitor.combine(&list, samples(t(sec), system, used))[0].cpu,
            None
        );
    }
    list[0].started = "new".into();
    assert_eq!(monitor.combine(&list, samples(t(14), 250, 75))[0].cpu, None);
    let miss = monitor.combine(&list, Samples::new());
    assert_eq!((miss[0].cpu, miss[0].ram), (None, None));
    assert_eq!(monitor.combine(&list, samples(t(18), 300, 85))[0].cpu, None);
    assert!(parse(&row().id, br#"{"id":"other"}"#).is_none());
    assert!(parse(&row().id, b"{}").is_none());
}

#[test]
fn a_missed_deadline_never_publishes_a_stale_sample() {
    assert!(read(&[&row().id], Instant::now()).is_err());
}

#[test]
fn cgroup_v2_cache_and_missing_counters() {
    let cache = |n| Cache {
        total_inactive_file: None,
        inactive_file: Some(n),
    };
    let ram = |usage, stats| Memory { usage, stats }.working_set();
    assert_eq!(ram(Some(350), Some(cache(30))), Some(320));
    assert_eq!(ram(None, Some(cache(30))), None);
    assert_eq!(ram(Some(350), Some(cache(400))), Some(350));
    assert_eq!(ram(Some(350), None), Some(350));
}

#[test]
#[ignore = "reads local Docker Desktop counters, without changing any container"]
fn probe_desktop_stats() {
    let inventory = crate::docker::list().unwrap();
    let projects = inventory.iter().filter(|i| i.project.is_some()).count();
    let list = inventory
        .into_iter()
        .map(|i| i.container)
        .collect::<Vec<_>>();
    println!("{} containers, {projects} with Compose labels", list.len());
    let mut monitor = Monitor::default();
    let mut complete = 0;
    for index in 0..9 {
        let start = Instant::now();
        let frame = monitor.sample(&list).unwrap();
        let cpu = frame.items.iter().map(|i| i.cpu).sum::<Option<f64>>();
        let ram = frame.items.iter().map(|i| i.ram).sum::<Option<u64>>();
        let duration = start.elapsed();
        println!(
            "sample {index} in {} ms, host {}, Docker CPU {cpu:.2?}, bytes {ram:?}, WSL CPU {:.2?}, bytes {:?}",
            duration.as_millis(),
            frame.processors,
            frame.wsl_cpu,
            frame.wsl_ram
        );
        assert!(frame.processors > 0);
        if index == 0 {
            assert!(frame.items.iter().all(|i| i.cpu.is_none()));
        } else if cpu.is_some() && ram.is_some() {
            complete += 1;
        }
        if index < 8 {
            thread::sleep(Duration::from_secs(2).saturating_sub(duration));
        }
    }
    assert!(list.is_empty() || complete > 0);
}
