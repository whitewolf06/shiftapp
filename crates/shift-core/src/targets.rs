//! On-demand tray candidates. Open only allowlisted images and never request write access.
use std::{mem::size_of, ptr::from_mut};
use windows::{
    Win32::{
        Foundation::{ERROR_NO_MORE_FILES, FILETIME, HANDLE, STILL_ACTIVE},
        Security::{
            CopySid, GetTokenInformation, PSID, SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER,
            TokenSessionId, TokenUser,
        },
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::{
                ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, GetExitCodeProcess,
                GetPriorityClass, GetProcessTimes, NORMAL_PRIORITY_CLASS, OpenProcess,
                OpenProcessToken, PROCESS_CREATION_FLAGS, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        },
    },
    core::{Owned, PWSTR},
};

#[derive(Debug)]
pub struct Candidate {
    pub pid: u32,
    pub creation: u64,
    pub label: String,
}

// A SID is DWORD aligned. The tail stays zeroed so equal-length copies compare by value.
type Sid = [u32; SECURITY_MAX_SID_SIZE as usize / size_of::<u32>()];

#[repr(C)]
#[derive(Default)]
struct UserInfo {
    user: TOKEN_USER,
    storage: Sid,
}

fn identity(process: HANDLE) -> windows::core::Result<(u32, Sid)> {
    let mut raw = HANDLE::default();
    let mut session = 0u32;
    let mut user = UserInfo::default();
    let mut copied = Sid::default();
    let mut bytes = 0;
    // SAFETY: process is a live process handle or the current process pseudo-handle.
    // Only a successful open transfers ownership. Both output buffers are aligned and
    // sized for the requested information class. Copy the returned SID before user moves.
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut raw)?;
        let token = Owned::new(raw);
        GetTokenInformation(
            *token,
            TokenSessionId,
            Some(from_mut(&mut session).cast()),
            size_of::<u32>() as u32,
            &mut bytes,
        )?;
        GetTokenInformation(
            *token,
            TokenUser,
            Some(from_mut(&mut user).cast()),
            size_of::<UserInfo>() as u32,
            &mut bytes,
        )?;
        CopySid(
            SECURITY_MAX_SID_SIZE,
            PSID(copied.as_mut_ptr().cast()),
            user.user.User.Sid,
        )?;
    }
    Ok((session, copied))
}

fn allowed(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "node.exe" | "esbuild.exe" | "vite.exe" | "cargo.exe" | "rustc.exe"
    ) || (lower.starts_with("seefactory-editor") && lower.ends_with(".exe"))
}

fn inspect(pid: u32, name: &str, owner: &(u32, Sid), path: &mut [u16]) -> Option<Candidate> {
    // SAFETY: a successful call returns a new non-inheritable handle to one process.
    let process =
        unsafe { Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?) };
    if identity(*process).ok()? != *owner {
        return None;
    }
    // SAFETY: the queried process handle is held until all of its metadata is read.
    let priority = unsafe { GetPriorityClass(*process) };
    if !matches!(
        PROCESS_CREATION_FLAGS(priority),
        NORMAL_PRIORITY_CLASS | ABOVE_NORMAL_PRIORITY_CLASS
    ) {
        return None;
    }

    // A PID from a ToolHelp snapshot might have been reused by an unrelated image.
    let mut length = path.len() as u32;
    // SAFETY: length is the writable capacity in UTF-16 code units, not bytes.
    unsafe {
        QueryFullProcessImageNameW(
            *process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
        .ok()?;
    }
    let file = path
        .get(..length as usize)?
        .rsplit(|&c| c == b'\\' as u16)
        .next()?;
    if !String::from_utf16(file).ok()?.eq_ignore_ascii_case(name) {
        return None;
    }

    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: independent FILETIME buffers remain valid for the synchronous call.
    unsafe {
        GetProcessTimes(*process, &mut created, &mut exited, &mut kernel, &mut user).ok()?;
    }
    let mut status = 0;
    // SAFETY: the query-only handle remains live and status is a writable DWORD.
    unsafe {
        GetExitCodeProcess(*process, &mut status).ok()?;
    }
    if status != STILL_ACTIVE.0 as u32 {
        return None;
    }
    let creation = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    let mut label = format!("{name} · PID {pid}");
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let mut memory = PROCESS_MEMORY_COUNTERS {
        cb: size,
        ..Default::default()
    };
    // SAFETY: size matches the output structure. Missing memory data is not a zero reading.
    if unsafe { GetProcessMemoryInfo(*process, &mut memory, size) }.is_ok() {
        let mib = memory.WorkingSetSize / (1024 * 1024);
        label.push_str(&format!(" · {mib} МиБ"));
    }
    Some(Candidate {
        pid,
        creation,
        label,
    })
}

pub fn list() -> Result<Vec<Candidate>, String> {
    // SAFETY: the pseudo-handle is valid for the current process and must not be closed.
    let owner = identity(unsafe { GetCurrentProcess() })
        .map_err(|e| format!("Не удалось определить текущего пользователя и сеанс. {e}"))?;
    // SAFETY: the snapshot handle is owned once, only after a successful API call.
    let snapshot = unsafe {
        Owned::new(
            CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
                .map_err(|e| format!("Не удалось получить список процессов. {e}"))?,
        )
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut candidates = Vec::new();
    let mut path = vec![0u16; 32768];
    // SAFETY: the snapshot remains open and dwSize describes the whole writable entry.
    let mut result = unsafe { Process32FirstW(*snapshot, &mut entry) };
    while result.is_ok() {
        let end = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        if let Ok(name) = String::from_utf16(&entry.szExeFile[..end])
            && allowed(&name)
            && let Some(item) = inspect(entry.th32ProcessID, &name, &owner, &mut path)
        {
            candidates.push((name.to_ascii_lowercase(), item));
        }
        // SAFETY: same snapshot and entry buffer as Process32FirstW. No field is borrowed.
        result = unsafe { Process32NextW(*snapshot, &mut entry) };
    }
    if let Err(error) = result
        && error.code() != ERROR_NO_MORE_FILES.to_hresult()
    {
        return Err(format!("Не удалось дочитать список процессов. {error}"));
    }
    candidates.sort_unstable_by(|(a, left), (b, right)| a.cmp(b).then(left.pid.cmp(&right.pid)));
    Ok(candidates.into_iter().map(|(_, item)| item).collect())
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn verifies_the_owner_and_live_image_on_a_real_handle() {
        // SAFETY: the current process pseudo-handle is always valid in this process.
        let owner = super::identity(unsafe { super::GetCurrentProcess() }).unwrap();
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_str().unwrap();
        let pid = std::process::id();
        let mut buffer = vec![0; 32768];
        let candidate = super::inspect(pid, name, &owner, &mut buffer).unwrap();
        assert_eq!(candidate.pid, pid);
        assert!(candidate.creation > 0);
        assert!(super::inspect(pid, "node.exe", &owner, &mut buffer).is_none());
        let foreign = (owner.0.wrapping_add(1), owner.1);
        assert!(super::inspect(pid, name, &foreign, &mut buffer).is_none());
    }

    #[test]
    fn matches_exact_developer_names_and_editor_variants_only() {
        for name in [
            "NODE.EXE",
            "esbuild.exe",
            "Vite.exe",
            "cargo.exe",
            "rustc.exe",
            "SeeFactory-Editor.exe",
            "SeeFactory-Editor-v31.exe",
        ] {
            assert!(allowed(name), "{name}");
        }
        for name in [
            "node.exe.bak",
            "node-helper.exe",
            "SeeFactory.exe",
            "other-SeeFactory-Editor.exe",
            "SeeFactory-Editor.cmd",
            "shift-core.exe",
        ] {
            assert!(!allowed(name), "{name}");
        }
    }
}
