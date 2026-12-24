//! Only check same-session candidates with an exact configured basename.
use super::{identity, metrics};
use crate::diagnostics::Snapshot;
use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct Scanner {
    buffer: Snapshot,
    owner: Option<identity::Owner>,
    path: Vec<u16>,
}

impl Scanner {
    pub fn running(&mut self, paths: &[PathBuf]) -> Option<bool> {
        if self.owner.is_none() {
            self.owner = Some(identity::current().ok()?);
        }
        let owner = self.owner.as_ref()?;
        let list = self.buffer.read()?;
        let mut denied = false;
        let names: Vec<_> = paths
            .iter()
            .filter_map(|p| p.file_name()?.to_str())
            .map(|n| n.to_lowercase())
            .collect();
        for p in list {
            if p.session != owner.0
                || !names
                    .iter()
                    .any(|n| n.encode_utf16().count() == p.name.len())
            {
                continue;
            }
            let name = String::from_utf16_lossy(p.name);
            if !names.contains(&name.to_lowercase()) {
                continue;
            }
            self.path.resize(32768, 0);
            self.path.fill(0);
            let Some(handle) = identity::verified(p.key.0, &name, owner, &mut self.path) else {
                denied = true;
                continue;
            };
            if metrics::Sample::read(&handle)?.creation != p.key.1 {
                return None;
            }
            let len = self.path.iter().position(|&c| c == 0)?;
            let image = String::from_utf16(&self.path[..len]).ok()?;
            if matched(paths, &image) && identity::alive(&handle) {
                return Some(true);
            }
        }
        // An access error is not evidence of a game exiting.
        (!denied).then_some(false)
    }
}

fn matched(paths: &[PathBuf], image: &str) -> bool {
    paths.iter().any(|p| {
        p.to_str()
            .is_some_and(|s| s.to_lowercase() == image.to_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uses_full_image_for_a_live_process() {
        let mut scanner = Scanner::default();
        let path = std::env::current_exe().unwrap();
        assert_eq!(scanner.running(std::slice::from_ref(&path)), Some(true));
        let mut other = path.clone();
        other.pop();
        other.push("other");
        other.push(path.file_name().unwrap());
        assert_eq!(scanner.running(&[other]), Some(false));
    }
}
