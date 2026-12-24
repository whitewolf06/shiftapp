use super::*;
use shift_core::profile::Engine;
use std::{
    fs,
    process::{Command, Stdio},
};

#[test]
fn node_scope_checks_the_project_and_restores_just_its_own_fixture() {
    let dir = std::env::temp_dir().join(format!("shift-node-rule-{}", std::process::id()));
    let root = dir.join("demo");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join(".git"), "").unwrap();
    let mut child = Command::new("node.exe")
        .args(["-e", "process.stdin.resume()"])
        .current_dir(&root)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let name = "node.exe";
    let owner = identity::current().unwrap();
    let mut path = vec![0; 32768];
    let handle = identity::verified(child.id(), name, &owner, &mut path).unwrap();
    let key = (child.id(), metrics::Sample::read(&handle).unwrap().creation);
    let other = dir.join("other").join("demo");
    let include = Scope::NodeExcept(BTreeSet::from([other]));
    let skip = Scope::NodeExcept(BTreeSet::from([project_root(&root).unwrap()]));
    assert!(include.candidate(name) && !include.candidate("cargo.exe"));
    assert_eq!(inspect(name, key, &owner, &skip, &mut path), Some(false));
    assert_eq!(inspect(name, key, &owner, &include, &mut path), Some(true));
    let mut engine = Engine::new(dir.clone());
    engine.select_group(&[key]).unwrap();
    engine.use_automatic_only(true);
    assert!(engine.identities().is_empty());
    engine.follow(&[key], &[]).unwrap();
    assert_eq!(engine.automatic(), [key]);
    assert_eq!(metrics::eligible(&handle), Some(false));
    engine.work().unwrap();
    assert_eq!(metrics::eligible(&handle), Some(true));
    engine.use_automatic_only(false);
    assert_eq!(engine.identities(), [key]);
    drop(child.stdin.take());
    child.wait().unwrap();
    fs::remove_dir_all(dir).unwrap();
}
