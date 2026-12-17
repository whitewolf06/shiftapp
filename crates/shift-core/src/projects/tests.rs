use super::*;
use std::fs;

fn candidate(pid: u32, cwd: Option<&Path>) -> Candidate {
    Candidate {
        pid,
        creation: pid.into(),
        name: "node.exe".into(),
        parent_pid: 1,
        cpu_percent: Some(1.25),
        working_set: Some(3),
        private_bytes: Some(5),
        eligible: true,
        cwd: cwd.map(Path::to_owned),
    }
}

#[test]
fn separates_same_names_and_nested_repositories_and_sums_valid_samples() {
    let base = std::env::temp_dir().join(format!(
        "shift-roots-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&base).unwrap();
    let a = base.join(r"a\один проект");
    let b = base.join(r"b\один проект");
    let package = a.join("child");
    let nested = package.join("repo");
    let dependency = package.join(r"node_modules\vite");
    for folder in [&a, &b, &nested, &dependency] {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join(".git"), "gitdir: test").unwrap();
    }
    fs::write(package.join("package.json"), "{}").unwrap();
    let mut missing = candidate(3, Some(&b));
    missing.private_bytes = None;
    let groups = group(vec![
        candidate(1, Some(&a)),
        candidate(2, Some(&dependency)),
        missing,
        candidate(4, Some(&nested)),
        candidate(5, None),
    ]);
    assert_eq!(groups.len(), 4);
    assert_eq!(groups[0].members.len(), 2);
    assert_eq!(groups[0].cpu_percent, Some(2.5));
    assert_eq!(groups[0].working_set, Some(6));
    assert_eq!(groups[0].private_bytes, Some(10));
    assert_eq!(groups[0].root, canonical(&a));
    assert!(
        groups
            .iter()
            .any(|p| p.root == canonical(&b) && p.private_bytes.is_none())
    );
    assert!(groups.iter().any(|p| p.root == canonical(&nested)));
    assert!(groups.last().unwrap().root.is_none());
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn unknown_directories_do_not_inherit_projects_by_name_or_parent() {
    let mut original = candidate(1, None);
    original.cwd = Some(std::env::current_dir().unwrap());
    let mut child = candidate(2, None);
    child.parent_pid = original.pid;
    let groups = group(vec![original, child]);
    assert_eq!(groups.len(), 2);
    assert!(groups[1].root.is_none());
    assert_eq!(groups[1].members[0].pid, 2);
    assert!(project_root(Path::new(r"\\server\share\work")).is_none());
}

#[test]
fn watching_requires_an_explicit_complete_project_from_the_snapshot() {
    let cwd = std::env::current_dir().unwrap();
    let groups = group(vec![candidate(1, Some(&cwd)), candidate(2, Some(&cwd))]);
    let root = groups[0].root.clone().unwrap();
    let select = |ids: &[u32]| {
        Selection::checked(
            &groups,
            &ids.iter().map(|&id| (id, u64::from(id))).collect(),
        )
        .unwrap()
    };
    let watch = std::slice::from_ref(&root);
    assert!(select(&[1, 2]).roots.is_empty());
    assert!(select(&[1]).watch(&groups, watch).is_none());
    assert!(
        select(&[1, 2])
            .watch(&groups, &[root.join("other")])
            .is_none()
    );
    assert!(
        select(&[1, 2])
            .watch(&groups, &[root.clone(), root.clone()])
            .is_none()
    );
    assert!(
        select(&[1, 2])
            .watch(&groups, watch)
            .unwrap()
            .roots
            .contains(&root)
    );
}
