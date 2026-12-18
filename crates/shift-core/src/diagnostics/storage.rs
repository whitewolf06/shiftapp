use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{self, BufWriter, Read, Write},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(super) const LIMIT: u64 = 1 << 30;
pub(super) const PART: u64 = 32 << 20;
const SIGNATURE: &[u8] = b"shiftapp_utc,elapsed_ms,game,";
const REPARSE: u32 = 0x400;

#[derive(Default, Clone, Copy, serde::Serialize)]
pub(super) struct Usage {
    pub bytes: u64,
    pub files: usize,
}

pub(super) fn ensure_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    check_dir(dir)
}

pub(super) fn check_dir(dir: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(dir)?;
    if !m.is_dir() || m.file_attributes() & REPARSE != 0 {
        return Err(io::Error::other(
            "Для записи нужна обычная папка без перенаправления.",
        ));
    }
    Ok(())
}

pub(super) fn owned(path: &Path) -> io::Result<bool> {
    let Some(id) = path
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("shiftapp-"))
        .and_then(|s| s.strip_suffix(".csv"))
    else {
        return Ok(false);
    };
    if id.len() != 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(false);
    }
    let m = fs::symlink_metadata(path)?;
    if !m.is_file() || m.file_attributes() & REPARSE != 0 || m.len() < SIGNATURE.len() as u64 {
        return Ok(false);
    }
    let mut bytes = [0; SIGNATURE.len()];
    File::open(path)?.read_exact(&mut bytes)?;
    Ok(bytes == SIGNATURE)
}

struct Archive {
    files: VecDeque<(PathBuf, u64)>,
    usage: Usage,
}

impl Archive {
    fn scan(dir: &Path) -> io::Result<Self> {
        let mut files = Vec::new();
        let mut bytes = 0;
        if dir.try_exists()? {
            check_dir(dir)?;
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                if owned(&entry.path())? {
                    // Directory enumeration on Windows can cache the creation-time
                    // length until the last handle closes. Read the current length.
                    let size = fs::metadata(entry.path())?.len();
                    files.push((entry.path(), size));
                    bytes += size;
                }
            }
        }
        files.sort_unstable();
        Ok(Self {
            usage: Usage {
                bytes,
                files: files.len(),
            },
            files: files.into(),
        })
    }
    fn reserve(&mut self, dir: &Path, add: u64, limit: u64) -> io::Result<()> {
        while self.usage.bytes + add > limit {
            let Some((path, size)) = self.files.front() else {
                return Err(io::Error::other("Недостаточно места в журнале."));
            };
            check_dir(dir)?;
            if !owned(path)? || fs::metadata(path)?.len() != *size {
                return Err(io::Error::other(
                    "Старый журнал изменился. Проверь папку диагностики.",
                ));
            }
            fs::remove_file(path)?;
            self.usage.bytes -= size;
            self.usage.files -= 1;
            self.files.pop_front();
        }
        Ok(())
    }
}

pub(super) fn usage(dir: &Path) -> io::Result<Usage> {
    Ok(Archive::scan(dir)?.usage)
}

pub(super) struct Log {
    dir: PathBuf,
    archive: Archive,
    current: Option<(BufWriter<File>, PathBuf, u64)>,
    last: Instant,
    part: u64,
    limit: u64,
}

impl Log {
    pub fn new(dir: &Path) -> io::Result<Self> {
        ensure_dir(dir)?;
        Ok(Self {
            dir: dir.into(),
            archive: Archive::scan(dir)?,
            current: None,
            last: Instant::now(),
            part: PART,
            limit: LIMIT,
        })
    }

    fn rotate(&mut self, header: &str, row: u64) -> io::Result<()> {
        self.flush()?;
        if let Some((file, path, size)) = self.current.take() {
            drop(file);
            self.archive.files.push_back((path, size));
        }
        check_dir(&self.dir)?;
        let ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let path = self.dir.join(format!("shiftapp-{ns:020}.csv"));
        let mut file = BufWriter::with_capacity(64 * 1024, File::create_new(&path)?);
        let size = header.len() as u64;
        self.archive.reserve(&self.dir, size + row, self.limit)?;
        file.write_all(header.as_bytes())?;
        self.archive.usage.files += 1;
        self.archive.usage.bytes += size;
        self.current = Some((file, path, size));
        Ok(())
    }

    pub fn append(&mut self, header: &str, line: &str) -> io::Result<Usage> {
        let size = line.len() as u64;
        if header.len() as u64 + size > self.part || !header.as_bytes().starts_with(SIGNATURE) {
            return Err(io::Error::other("Неверный формат записи."));
        }
        if self
            .current
            .as_ref()
            .is_none_or(|(_, _, n)| n + size > self.part)
        {
            self.rotate(header, size)?;
        }
        self.archive.reserve(&self.dir, size, self.limit)?;
        let (file, _, n) = self.current.as_mut().unwrap();
        file.write_all(line.as_bytes())?;
        *n += size;
        self.archive.usage.bytes += size;
        if self.last.elapsed() >= Duration::from_secs(10) {
            self.flush()?;
        }
        Ok(self.archive.usage)
    }

    pub fn flush(&mut self) -> io::Result<()> {
        if let Some((file, _, _)) = &mut self.current {
            file.flush()?;
        }
        self.last = Instant::now();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotate_only_own_completed_csv_files() {
        let root = std::env::temp_dir().join(format!(
            "shift-log-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut log = Log::new(&root).unwrap();
        let user = root.join("shiftapp-00000000000000000001.csv");
        fs::write(&user, b"unrelated content that must survive").unwrap();
        fs::write(root.join("notes.csv"), SIGNATURE).unwrap();
        let header = "shiftapp_utc,elapsed_ms,game,cpu_pct\n";
        let line = "t,1,0,10\n";
        log.part = (header.len() + 2 * line.len()) as u64;
        log.limit = 2 * log.part;
        let mut first = None;
        for i in 0..5 {
            let usage = log.append(header, line).unwrap();
            if i == 0 {
                first = Some(log.current.as_ref().unwrap().1.clone());
            }
            assert!(usage.files <= 2 && usage.bytes <= log.limit);
        }
        log.flush().unwrap();
        assert!(!first.unwrap().exists());
        let archive = Archive::scan(&root).unwrap();
        assert_eq!(archive.usage.files, 2);
        assert_eq!(archive.usage.bytes, log.archive.usage.bytes);
        assert_eq!(
            fs::read(user).unwrap(),
            b"unrelated content that must survive"
        );
        assert!(root.join("notes.csv").exists());
        drop(log);
        fs::remove_dir_all(root).unwrap();
    }
}
