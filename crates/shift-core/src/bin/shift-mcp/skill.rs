use shift_core::agents::channel;
use std::{fs, io, path::Path};

pub const TEXT: &str = include_str!("../../../assets/shiftapp/SKILL.md");
pub const URI: &str = "skill://shiftapp/SKILL.md";

/// Install locally only when the owner explicitly opts in through the executable arguments.
/// Publishing a populated directory on Windows cannot replace another populated directory.
pub fn install(home: &Path) -> io::Result<bool> {
    let root = home.join(".agents/skills");
    let target = root.join("shiftapp");
    let file = target.join("SKILL.md");
    if file.is_file() {
        return Ok(false);
    }
    if target.try_exists()? {
        if file.is_file() {
            return Ok(false);
        }
        return Err(io::Error::other("Existing skill directory has no SKILL.md"));
    }
    fs::create_dir_all(&root)?;
    let stage = root.join(format!(".shiftapp-{}", channel::identifier()?));
    fs::create_dir(&stage)?;
    let tmp = stage.join("SKILL.md");
    let result = fs::write(&tmp, TEXT).and_then(|_| fs::rename(&stage, &target));
    if let Err(error) = result {
        let _ = fs::remove_file(tmp);
        let _ = fs::remove_dir(stage);
        if file.is_file() {
            return Ok(false);
        }
        return Err(error);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrent_install_and_user_edits_are_preserved() {
        let dir = std::env::temp_dir().join(channel::identifier().unwrap());
        let count = std::thread::scope(|scope| {
            let tasks: Vec<_> = (0..5).map(|_| scope.spawn(|| install(&dir))).collect();
            tasks
                .into_iter()
                .map(|h| u8::from(h.join().unwrap().unwrap()))
                .sum::<u8>()
        });
        assert_eq!(count, 1);
        let file = dir.join(".agents/skills/shiftapp/SKILL.md");
        assert_eq!(fs::read_to_string(&file).unwrap(), TEXT);
        fs::write(&file, "personal").unwrap();
        assert!(!install(&dir).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), "personal");
        fs::remove_dir_all(dir).unwrap();
    }
}
