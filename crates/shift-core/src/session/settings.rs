//! Opted-in selections survive restart separately from the recovery journals.
use crate::docker;
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

const LIMIT: usize = 512 * 1024;

pub(super) fn store(dir: &Path, name: &str, value: &impl serde::Serialize) -> Result<(), String> {
    fn save(dir: &Path, name: &str, value: &impl serde::Serialize) -> io::Result<()> {
        let bytes = serde_json::to_vec(value)?;
        if bytes.len() > LIMIT {
            return Err(io::Error::other("Слишком много настроек."));
        }
        let temp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
        let mut file = fs::File::create_new(&temp)?;
        let outcome = file.write_all(&bytes).and_then(|_| file.sync_all());
        drop(file);
        if let Err(e) = outcome.and_then(|_| fs::rename(&temp, dir.join(name))) {
            let _ = fs::remove_file(temp);
            return Err(e);
        }
        Ok(())
    }
    save(dir, name, value).map_err(|e| format!("Не удалось сохранить {name}. {e}"))
}

pub(super) fn load<T: serde::de::DeserializeOwned + Default>(
    dir: &Path,
    name: &str,
) -> Result<T, String> {
    use std::{io::Read, os::windows::fs::MetadataExt};
    let path = dir.join(name);
    let error = || format!("Проверь {name}. Настройки не загружены.");
    let meta = match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        Err(_) => return Err(error()),
        Ok(m) => m,
    };
    if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > LIMIT as u64 {
        return Err(error());
    }
    let file = fs::File::open(path).map_err(|_| error())?;
    serde_json::from_reader(file.take((LIMIT + 1) as u64)).map_err(|_| error())
}

pub(super) const ROOTS: &str = "projects-v1.json";
pub(super) const DOCKER: &str = "containers-v1.json";

pub(super) fn read_projects(dir: &Path) -> Result<BTreeSet<PathBuf>, String> {
    let saved: BTreeSet<PathBuf> = load(dir, ROOTS)?;
    if saved
        .iter()
        .any(|p| !p.is_absolute() || !crate::projects::on_local_drive(p))
    {
        return Err("В списке проектов есть неверный путь.".into());
    }
    Ok(saved)
}

pub(super) fn read_containers(dir: &Path) -> Result<Vec<docker::Entry>, String> {
    let items: Vec<docker::Entry> = load(dir, DOCKER)?;
    let original: Vec<_> = items.iter().map(|e| e.original.clone()).collect();
    let choices: Vec<_> = items.into_iter().map(|e| e.choice).collect();
    // Full ID, start time, limits and run state are checked again before changing anything.
    docker::select(&original, &choices)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_paths_persist_and_invalid_input_is_not_applied() {
        let dir = std::env::temp_dir().join(format!("shift-preferences-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let roots = BTreeSet::from([dir.clone()]);
        assert!(read_projects(&dir).unwrap().is_empty());
        store(&dir, ROOTS, &roots).unwrap();
        assert_eq!(read_projects(&dir).unwrap(), roots);
        store(&dir, ROOTS, &["relative"]).unwrap();
        assert!(read_projects(&dir).is_err());
        store(&dir, DOCKER, &["docker"]).unwrap();
        assert!(read_containers(&dir).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
#[cfg(test)]
#[test]
fn restart_resolves_only_saved_root_and_clear_removes_it() {
    use crate::{
        config::Config,
        projects::Selection,
        session::{Action, Session},
    };
    use std::process::{Command, Stdio};
    let dir = std::env::temp_dir().join(format!("shift-resume-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let cfg = Config {
        dir: dir.clone(),
        test: true,
        test_shift: true,
        inventory: None,
        project: None,
        pid: None,
    };
    let paths = ["a", "b"].map(|p| dir.join(p).join("project"));
    let mut children = Vec::new();
    for path in &paths {
        fs::create_dir_all(path).unwrap();
        fs::write(path.join(".git"), "").unwrap();
        children.push(
            Command::new("node.exe")
                .current_dir(path)
                .args(["-e", "process.stdin.resume()"])
                .stdin(Stdio::piped())
                .spawn()
                .unwrap(),
        );
    }
    let (mut first, _) = Session::open(&cfg);
    let selection = Selection::from_path(&paths[0], None).unwrap();
    let chosen = first.apply(Action::Choose(selection));
    assert!(chosen.error.is_none(), "{:?}", chosen.error);
    drop(first);
    let (mut next, state) = Session::open(&cfg);
    assert_eq!(state.members, chosen.members);
    assert_eq!(state.members.len(), 1);
    assert_eq!(state.members[0].0, children[0].id());
    assert!(!state.active);
    assert!(next.apply(Action::Clear).error.is_none());
    drop(next);
    let (last, empty) = Session::open(&cfg);
    assert!(empty.members.is_empty() && empty.roots.is_empty());
    drop(last);
    for mut child in children {
        drop(child.stdin.take());
        child.wait().unwrap();
    }
    fs::remove_dir_all(dir).unwrap();
}
