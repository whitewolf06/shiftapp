use super::*;
use crate::targets::Candidate;

fn project(known: bool) -> Project {
    Project {
        name: "Build & test".into(),
        root: known.then(|| r"C:\Build & test".into()),
        cpu_percent: None,
        working_set: None,
        private_bytes: None,
        members: vec![Candidate {
            pid: 20,
            creation: 45,
            name: "node.exe".into(),
            parent_pid: 1,
            cpu_percent: None,
            working_set: None,
            private_bytes: None,
            eligible: true,
            cwd: None,
        }],
    }
}

#[test]
fn staged_selection_combines_projects_and_toggles_partial_groups() {
    let mut picker = Picker::default();
    let group = vec![(20, 45), (30, 55)];
    assert!(!picker.edit(Edit::Toggle(vec![(20, 45)])));
    assert!(!picker.edit(Edit::Toggle(group.clone())));
    assert!(!picker.edit(Edit::Toggle(vec![(40, 70)])));
    assert_eq!(picker.selected.len(), 3);
    assert!(!picker.edit(Edit::Toggle(group.clone())));
    assert_eq!(picker.selected, Checked::from([(40, 70)]));
    assert!(picker.edit(Edit::Only(group)));
    assert_eq!(picker.selected.len(), 2);
    assert!(!picker.edit(Edit::Clear));
    assert!(picker.selected.is_empty());
}

#[test]
fn unknown_groups_never_get_bulk_actions_and_game_is_read_only() {
    let mut picker = Picker::default();
    let unassigned = picker.build(&[project(false)], false).unwrap();
    // SAFETY: root and child menus are live on the current thread.
    unsafe {
        let sub = GetSubMenu(unassigned.0, 2);
        assert!(!sub.is_invalid());
        assert_eq!(GetMenuItemCount(Some(sub)), 3);
    }
    assert!(
        !picker
            .edits
            .iter()
            .any(|e| matches!(e, Edit::Project(_, _, true)))
    );
    let known = project(true);
    picker.build(std::slice::from_ref(&known), false).unwrap();
    assert!(
        picker
            .edits
            .iter()
            .any(|e| matches!(e, Edit::Project(_, _, true)))
    );
    picker.build(std::slice::from_ref(&known), true).unwrap();
    assert_eq!(picker.edits.len(), 1);
    assert!(Selection::checked(&[known], &Checked::from([(20, 46)])).is_none());
}
