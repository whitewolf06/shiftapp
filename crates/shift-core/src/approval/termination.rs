//! One confirmed Node.js process. Only the approval module can call this adapter.
//! The caller revalidates the user's decision and project
//! on a fresh snapshot while the handle to the original process remains open.
use windows::{
    Win32::{
        Foundation::{ERROR_INVALID_PARAMETER, FILETIME, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
            WaitForSingleObject,
        },
    },
    core::{Error, Owned, PWSTR},
};

const WAIT_MS: u32 = 2_000;

pub(super) fn finish(
    pid: u32,
    creation: u64,
    recheck: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if pid <= 4 || pid == std::process::id() || creation == 0 {
        return Err(format!(
            "Завершение PID {pid} запрещено. Проверьте выбор процесса."
        ));
    }
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
    // SAFETY: the non-inheritable handle is owned exactly once, only after a successful open.
    let process = unsafe {
        Owned::new(OpenProcess(access, false, pid).map_err(|err| {
            if err.code() == ERROR_INVALID_PARAMETER.to_hresult() {
                format!("Процесс с PID {pid} уже завершился.")
            } else {
                format!("Не удалось открыть PID {pid}. Команду завершения не отправляли. {err}")
            }
        })?)
    };
    require_live(*process, pid)?;
    let created = creation_time(*process).map_err(|err| {
        format!("Завершение PID {pid} отменено. Не удалось проверить время запуска. {err}")
    })?;
    if created != creation {
        return Err(format!(
            "PID {pid} уже занят другим процессом. Завершение отменено."
        ));
    }
    let node = node_image(*process).map_err(|err| {
        format!("Не удалось проверить имя процесса с PID {pid}. Завершение отменено. {err}")
    })?;
    if !node {
        return Err(format!(
            "Для PID {pid} завершение отменено. Выбрать можно только node.exe."
        ));
    }

    require_live(*process, pid)?;
    recheck().map_err(|why| format!("Завершение PID {pid} отменено. {why}"))?;
    require_live(*process, pid)?;
    // SAFETY: the same owned handle with terminate access has remained open since verification.
    // Never reopen by PID after the callback or act on any related process.
    if let Err(err) = unsafe { TerminateProcess(*process, 1) } {
        if matches!(exited(*process, 0), Ok(true)) {
            return Err(format!(
                "Процесс с PID {pid} уже завершился до выполнения команды."
            ));
        }
        return Err(format!("Не удалось завершить PID {pid}. {err}"));
    }
    match exited(*process, WAIT_MS) {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!(
            "Команда отправлена. За 2 секунды Windows не подтвердила завершение PID {pid}."
        )),
        Err(err) => Err(format!(
            "Команда отправлена. Не удалось проверить, завершился ли PID {pid}. {err}"
        )),
    }
}

fn require_live(process: HANDLE, pid: u32) -> Result<(), String> {
    match exited(process, 0) {
        Ok(false) => Ok(()),
        Ok(true) => Err(format!("Процесс с PID {pid} уже завершился.")),
        Err(err) => Err(format!(
            "Не удалось проверить состояние PID {pid}. Завершение отменено. {err}"
        )),
    }
}

fn exited(process: HANDLE, timeout: u32) -> Result<bool, Error> {
    // SAFETY: the owner holds the process handle with SYNCHRONIZE access throughout the wait.
    match unsafe { WaitForSingleObject(process, timeout) } {
        WAIT_OBJECT_0 => Ok(true),
        WAIT_TIMEOUT => Ok(false),
        _ => Err(Error::from_win32()),
    }
}

fn creation_time(process: HANDLE) -> Result<u64, Error> {
    let mut created = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: the caller retains a queryable handle and every FILETIME is a separate live output.
    unsafe { GetProcessTimes(process, &mut created, &mut exit, &mut kernel, &mut user) }?;
    Ok(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
}

fn node_image(process: HANDLE) -> Result<bool, Error> {
    let mut path = vec![0u16; 32_768];
    let mut units = path.len() as u32;
    // SAFETY: units counts writable UTF-16 code units. Both the buffer and handle remain live.
    unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut units,
        )
    }?;
    Ok(path.get(..units as usize).is_some_and(is_node))
}

fn is_node(path: &[u16]) -> bool {
    path.rsplit(|&c| c == b'\\' as u16)
        .next()
        .and_then(|name| String::from_utf16(name).ok())
        .is_some_and(|name| name.eq_ignore_ascii_case("node.exe"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Read,
        os::windows::{io::AsRawHandle, process::CommandExt},
        process::{Child, Command, Stdio},
    };
    use windows::Win32::System::Threading::CREATE_NO_WINDOW;

    struct Node(Child);

    impl Node {
        fn start() -> Self {
            let script = "setTimeout(() => process.exit(0), 15000);
                process.stdin.on('end', () => process.exit(0));
                process.stdin.resume();
                process.stdout.write('1');";
            let mut node = Self(
                Command::new("node.exe")
                    .args(["--eval", script])
                    .env_remove("NODE_OPTIONS")
                    .env_remove("NODE_PATH")
                    .creation_flags(CREATE_NO_WINDOW.0)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                    .expect("Для теста нужен node.exe в PATH"),
            );
            let mut ready = [0];
            node.0
                .stdout
                .take()
                .unwrap()
                .read_exact(&mut ready)
                .unwrap();
            assert_eq!(ready, [b'1']);
            node
        }

        fn identity(&self) -> (u32, u64) {
            let created = creation_time(HANDLE(self.0.as_raw_handle())).unwrap();
            (self.0.id(), created)
        }

        fn live(&mut self) -> bool {
            self.0.try_wait().unwrap().is_none()
        }
    }

    impl Drop for Node {
        fn drop(&mut self) {
            // EOF lets the fixture exit normally. A timer also bounds its lifetime after a panic.
            drop(self.0.stdin.take());
            let _ = self.0.wait();
        }
    }

    #[test]
    fn rejects_protected_ids_and_lookalike_names() {
        for pid in [0, 1, 2, 3, 4, std::process::id()] {
            assert!(finish(pid, 1, || panic!("unexpected callback")).is_err());
        }
        for (name, expected) in [
            (r"C:\node\NODE.EXE", true),
            (r"C:\node.exe\other.exe", false),
            (r"C:\my-node.exe", false),
            (r"C:\node.exe.bak", false),
        ] {
            assert_eq!(is_node(&name.encode_utf16().collect::<Vec<_>>()), expected);
        }
    }

    #[test]
    fn only_the_verified_child_exits_after_explicit_approval() {
        let mut target = Node::start();
        let mut control = Node::start();
        let (pid, created) = target.identity();
        assert!(finish(pid, created + 1, || panic!("unexpected callback")).is_err());
        assert!(target.live() && control.live());

        let mut checks = 0;
        let rejected = finish(pid, created, || {
            checks += 1;
            Err("Проверка отклонена.".into())
        });
        assert!(rejected.unwrap_err().contains("Проверка отклонена."));
        assert_eq!(checks, 1);
        assert!(target.live() && control.live());

        finish(pid, created, || {
            checks += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(checks, 2);
        assert_eq!(target.0.try_wait().unwrap().unwrap().code(), Some(1));
        assert!(control.live());
    }

    #[test]
    fn natural_exit_during_recheck_cancels_the_request() {
        let mut target = Node::start();
        let (pid, created) = target.identity();
        let result = finish(pid, created, || {
            drop(target.0.stdin.take());
            assert!(target.0.wait().unwrap().success());
            Ok(())
        });
        assert!(result.unwrap_err().contains("уже завершился"));
    }
}
