use super::*;

#[test]
fn no_paths_or_formulas_in_names() {
    for name in [
        "",
        "C:/test.exe",
        "=cmd",
        "-calc.exe",
        "app,exe",
        "test\n.exe",
    ] {
        assert!(safe_name(&name.encode_utf16().collect::<Vec<_>>()).is_none());
    }
}

#[test]
fn wsl_in_the_system_session_is_visible_without_a_group() {
    let vm = "vmmemWSL".encode_utf16().collect::<Vec<_>>();
    let mut reading = Reading::default();
    let process = Process {
        parent: 0,
        private: 0,
        key: (89, 7),
        session: 0,
        ticks: 101,
        ws: 888 * MIB,
        name: &vm,
    };
    let mut previous = HashMap::from([((89, 7), 1)]);
    reading.processes(&[process], &[], None, &mut previous, Some(1600));
    assert_eq!(reading.wsl_cpu_pct, Some(6.25));
    assert_eq!(reading.wsl_ws_mib, Some(888));
    assert_eq!(reading.group_alive, Some(0));
    assert_eq!(reading.group_cpu_pct, None);
}

#[test]
fn reused_pid_does_not_contribute_to_the_selected_group() {
    let name = "NODE.exe".encode_utf16().collect::<Vec<_>>();
    let pid = std::process::id();
    let mut previous = HashMap::from([((pid, 1), 9)]);
    let mut reading = Reading::default();
    let mut p = Process {
        parent: 0,
        private: 0,
        key: (pid, 2),
        session: 3,
        ticks: 20,
        ws: 3 * MIB,
        name: &name,
    };
    reading.processes(
        std::slice::from_ref(&p),
        &[(pid, 1)],
        Some(pid),
        &mut previous,
        Some(100),
    );
    assert_eq!(reading.group_alive, Some(0));
    assert_eq!(reading.node_count, Some(1));
    assert_eq!(reading.foreground_cpu_pct, None);
    p.ticks += 10;
    reading.processes(&[p], &[(pid, 2)], Some(pid), &mut previous, Some(200));
    assert_eq!(reading.group_cpu_pct, Some(5.0));
    assert_eq!(reading.foreground_cpu_pct, Some(5.0));
    assert_eq!(reading.node_ws_mib, Some(3));
    assert_eq!(reading.wsl_ws_mib, None);
}
