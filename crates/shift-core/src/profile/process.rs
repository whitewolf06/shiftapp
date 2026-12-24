use super::{Priority, Target};
use windows::Win32::{
    Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, WAIT_OBJECT_0,
        WAIT_TIMEOUT,
    },
    System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass,
        GetProcessTimes, NORMAL_PRIORITY_CLASS, OpenProcess, PROCESS_CREATION_FLAGS,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SYNCHRONIZE,
        SetPriorityClass, WaitForSingleObject,
    },
};
use windows::core::Error;

pub(super) struct Process {
    handle: HANDLE,
    pub(super) target: Target,
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: only a successful OpenProcess constructs this owner. The handle never escapes.
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

impl Process {
    pub(super) fn open(pid: u32, writable: bool) -> Result<Option<Self>, String> {
        if pid == 0 || pid == std::process::id() {
            return Err("Нельзя выбрать системный процесс с PID 0 или сам ShiftApp.".into());
        }
        let mut access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
        if writable {
            access |= PROCESS_SET_INFORMATION;
        }
        // SAFETY: PID and access flags are values. The returned handle is owned and non-inheritable.
        let handle = match unsafe { OpenProcess(access, false, pid) } {
            Ok(handle) => handle,
            Err(err) if err.code() == ERROR_INVALID_PARAMETER.to_hresult() => return Ok(None),
            Err(err) => return Err(failure(pid, "открыть процесс", err)),
        };
        let mut process = Self {
            handle,
            target: Target { pid, creation: 0 },
        };
        // SAFETY: this live handle has SYNCHRONIZE access. The zero timeout never blocks.
        match unsafe { WaitForSingleObject(handle, 0) } {
            WAIT_OBJECT_0 => return Ok(None),
            WAIT_TIMEOUT => {}
            _ => return Err(failure(pid, "проверить процесс", Error::from_win32())),
        }
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // SAFETY: four independent output buffers remain valid for the entire synchronous call.
        unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) }
            .map_err(|err| failure(pid, "узнать время запуска", err))?;
        process.target.creation =
            (u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime);
        Ok(Some(process))
    }

    pub(super) fn priority(&self) -> Result<Priority, String> {
        // SAFETY: self owns the queried handle for the duration of the call.
        let class = unsafe { GetPriorityClass(self.handle) };
        if class == 0 {
            return Err(failure(
                self.target.pid,
                "узнать приоритет",
                Error::from_win32(),
            ));
        }
        Ok(match PROCESS_CREATION_FLAGS(class) {
            NORMAL_PRIORITY_CLASS => Priority::Normal,
            ABOVE_NORMAL_PRIORITY_CLASS => Priority::AboveNormal,
            BELOW_NORMAL_PRIORITY_CLASS => Priority::BelowNormal,
            _ => Priority::Other,
        })
    }

    pub(super) fn set_and_verify(&self, priority: Priority) -> Result<(), String> {
        let pid = self.target.pid;
        let class = match priority {
            Priority::Normal => NORMAL_PRIORITY_CLASS,
            Priority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
            Priority::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
            Priority::Other => return Err(super::unsupported(pid)),
        };
        // SAFETY: the handle remains pinned to the verified process, even if that PID is reused.
        unsafe { SetPriorityClass(self.handle, class) }
            .map_err(|err| failure(pid, "изменить приоритет", err))?;
        if self.priority()? != priority {
            return Err(format!("Не удалось подтвердить новый приоритет PID {pid}."));
        }
        Ok(())
    }
}

fn failure(pid: u32, action: &str, error: Error) -> String {
    if error.code() == ERROR_ACCESS_DENIED.to_hresult() {
        format!("Не удалось {action} для PID {pid}. Windows отказала в доступе.")
    } else {
        format!("Не удалось {action} для PID {pid}. {error}")
    }
}
