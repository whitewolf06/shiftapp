use std::env;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use windows::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows::core::HSTRING;

pub struct Config {
    pub dir: PathBuf,
    pub pid: Option<u32>,
    pub project: Option<PathBuf>,
    pub inventory: Option<PathBuf>,
    pub test: bool,
    pub test_shift: bool,
}

impl Config {
    pub fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Self, String> {
        let mut pid = None;
        let mut project = None;
        let mut inventory = None;
        let mut test_shift = false;
        let mut dir = None;
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--test-shift") if !test_shift => test_shift = true,
                Some("--test-dir") if dir.is_none() => {
                    let path = args
                        .next()
                        .map(PathBuf::from)
                        .filter(|p| p.is_absolute())
                        .ok_or("Нужен абсолютный путь к тестовой папке.")?;
                    dir = Some(path);
                }
                Some("--target-project") if project.is_none() && pid.is_none() => {
                    project = Some(
                        args.next()
                            .map(PathBuf::from)
                            .filter(|p| p.is_absolute())
                            .ok_or("Укажите полный путь к корню проекта.")?,
                    );
                }
                Some("--inventory") if inventory.is_none() => {
                    inventory = Some(
                        args.next()
                            .map(PathBuf::from)
                            .filter(|p| p.is_absolute())
                            .ok_or("Нужен полный путь к файлу снимка.")?,
                    );
                }
                Some("--target-pid") if pid.is_none() && project.is_none() => {
                    pid = Some(
                        args.next()
                            .and_then(|s| s.to_str()?.parse::<u32>().ok())
                            .filter(|&id| id > 4)
                            .ok_or("Проверьте PID выбранного процесса.")?,
                    );
                }
                _ => {
                    return Err(
                        "Укажите один параметр выбора — --target-project или --target-pid.".into(),
                    );
                }
            }
        }
        let test = dir.is_some();
        if test_shift && !test {
            return Err("Дополнительная клавиша Shift доступна только в тестовой папке.".into());
        }
        if inventory.is_some() && (!test || project.is_none()) {
            return Err("Тестовый снимок требует --test-dir и --target-project.".into());
        }
        let dir = dir
            .or_else(|| {
                env::var_os("LOCALAPPDATA").map(|root| PathBuf::from(root).join("ShiftApp"))
            })
            .ok_or("Не удалось найти папку LocalAppData.")?;
        Ok(Self {
            dir,
            pid,
            project,
            inventory,
            test,
            test_shift,
        })
    }

    pub fn lock(&self) -> Result<File, String> {
        fs::create_dir_all(&self.dir)
            .map_err(|e| format!("Не удалось создать папку ShiftApp. {e}"))?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .share_mode(0)
            .open(self.dir.join("instance.lock"))
            .map_err(|e| match e.raw_os_error() {
                Some(32) => "ShiftApp уже работает. Откройте меню в трее.".to_owned(),
                _ => format!("Не удалось открыть папку ShiftApp. {e}"),
            })?;
        if self.test {
            let _ = fs::remove_file(self.dir.join("ready.json"));
        }
        Ok(lock)
    }

    pub fn report(&self, sequence: u64, data: &serde_json::Value) -> Result<(), String> {
        let tmp = self.dir.join("ready.tmp");
        // Publish each acknowledgement once. A polling reader can still have the
        // previous snapshot open on Windows when the next command completes.
        let name = if sequence == 0 {
            "ready.json".to_owned()
        } else {
            format!("reply-{}-{sequence}.json", std::process::id())
        };
        let path = self.dir.join(name);
        fs::write(&tmp, data.to_string()).map_err(|e| e.to_string())?;
        // SAFETY: HSTRING owns the two terminated paths for this synchronous call.
        unsafe {
            MoveFileExW(
                &HSTRING::from(tmp.as_os_str()),
                &HSTRING::from(path.as_os_str()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
            .map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_invalid_options() {
        for args in [
            vec!["--target-pid", "0"],
            vec!["--target-pid", "-1"],
            vec!["--target-pid"],
            vec!["--target-pid", "20", "--target-pid", "21"],
            vec!["--test-dir", "relative"],
            vec!["--target-project", "relative"],
            vec!["--target-project", r"C:\work", "--target-pid", "56"],
            vec!["--target-pid", "56", "--target-project", r"C:\work"],
            vec!["--inventory", r"C:\snapshot.json"],
            vec!["--unknown"],
            vec!["--test-shift"],
        ] {
            assert!(Config::parse(args.into_iter().map(OsString::from)).is_err());
        }
    }
    #[test]
    fn accepts_test_directory_with_spaces() {
        let config = Config::parse(
            ["--test-dir", r"C:\Shift Test", "--target-pid", "123"]
                .into_iter()
                .map(OsString::from),
        )
        .unwrap();
        assert_eq!(config.pid, Some(123));
        assert!(config.test);
    }
}
