use super::*;

#[test]
fn selection_is_not_proof_of_an_applied_limit() {
    let id = (77, 12);
    let mut rules = Rules::default();
    let project = DiagnosticProject {
        root: PathBuf::from(r"C:\src\api"),
        title: "api".into(),
        build: true,
        worktree: true,
    };
    assert_eq!(rules.reason(id, "node.exe", Some(&project)), "worktree");
    rules.roots.insert(project.root.clone());
    assert_eq!(rules.reason(id, "node.exe", Some(&project)), "missed");
    rules.node.enabled = true;
    rules.node.except.insert(r"C:\src\API".into());
    assert_eq!(rules.reason(id, "NODE.exe", Some(&project)), "node_except");
    assert_eq!(rules.reason(id, "cargo.exe", Some(&project)), "non_node");
    rules.selected.insert(id);
    assert_eq!(rules.reason(id, "node.exe", Some(&project)), "failed");
}

#[test]
fn only_same_lifetime_and_session_with_measured_load() {
    let name: Vec<_> = "tool.exe".encode_utf16().collect();
    let process = |pid, session, ticks| Process {
        key: (pid, 7),
        session,
        ticks,
        name: &name,
        parent: 0,
        ws: 9 << 20,
        private: 0,
    };
    let rows = [
        process(std::process::id(), 1, 1),
        process(11, 1, 350),
        process(12, 1, 180),
        process(13, 2, 400),
        process(14, 1, 9),
        process(15, 0, 10),
    ];
    let mut detail = Detail::default();
    let mut prev = HashMap::new();
    let rules = Rules::default();
    let run = |prev: &HashMap<_, _>, detail: &mut Detail| {
        report(&rows, prev, Some(1000), Some(12), &rules, detail)
    };
    assert!(run(&prev, &mut detail).is_none());
    prev.insert((11, 6), 0);
    assert_eq!(run(&prev, &mut detail).as_deref(), Some("empty"));
    for pid in 12..=15 {
        prev.insert((pid, 7), 0);
    }
    assert_eq!(
        run(&prev, &mut detail).as_deref(),
        Some("12~tool.exe~~18.00~9~foreground~0|15~tool.exe~~1.00~9~system~0")
    );
}
