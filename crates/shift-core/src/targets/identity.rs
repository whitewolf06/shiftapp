//! Scope all sampling to a verified process handle, never a name or bare PID.
use std::{mem::size_of, ptr::from_mut};
use windows::{
    Win32::{
        Foundation::{HANDLE, WAIT_TIMEOUT},
        Security::{
            CopySid, GetTokenInformation, PSID, SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER,
            TokenSessionId, TokenUser,
        },
        System::Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
            WaitForSingleObject,
        },
    },
    core::{Owned, PWSTR},
};

// A SID is DWORD aligned. The tail stays zeroed so equal-length copies compare by value.
type Sid = [u32; SECURITY_MAX_SID_SIZE as usize / size_of::<u32>()];

#[repr(C)]
#[derive(Default)]
struct UserInfo {
    user: TOKEN_USER,
    storage: Sid,
}

pub(super) type Owner = (u32, Sid);

pub(super) fn current() -> Result<Owner, String> {
    // SAFETY: the pseudo-handle refers to the current process and must not be closed.
    identity(unsafe { GetCurrentProcess() })
        .map_err(|e| format!("Не удалось определить текущего пользователя и сеанс. {e}"))
}

fn identity(process: HANDLE) -> windows::core::Result<Owner> {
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

pub(super) fn alive(process: &Owned<HANDLE>) -> bool {
    // SAFETY: the process handle has SYNCHRONIZE access. The zero timeout never blocks.
    unsafe { WaitForSingleObject(**process, 0) == WAIT_TIMEOUT }
}

pub(super) fn verified(
    pid: u32,
    name: &str,
    owner: &Owner,
    path: &mut [u16],
) -> Option<Owned<HANDLE>> {
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    // SAFETY: only a successful non-inheritable open creates an owned handle.
    let process = unsafe { Owned::new(OpenProcess(access, false, pid).ok()?) };
    let length = inspect(&process, owner, path)?;
    let file = path.get(..length)?.rsplit(|&c| c == b'\\' as u16).next()?;
    String::from_utf16(file)
        .ok()?
        .eq_ignore_ascii_case(name)
        .then_some(process)
}

pub(super) fn inspect(process: &Owned<HANDLE>, owner: &Owner, path: &mut [u16]) -> Option<usize> {
    if !alive(process) || identity(**process).ok()? != *owner {
        return None;
    }
    // A PID from a ToolHelp snapshot might have been reused by an unrelated image.
    let mut length = path.len() as u32;
    // SAFETY: length is the writable capacity in UTF-16 code units, not bytes.
    unsafe {
        QueryFullProcessImageNameW(
            **process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
        .ok()?;
    }
    Some(length as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_the_owner_and_live_image_on_a_real_handle() {
        let owner = current().unwrap();
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_str().unwrap();
        let pid = std::process::id();
        let mut buffer = vec![0; 32768];
        let handle = verified(pid, name, &owner, &mut buffer).unwrap();
        assert!(alive(&handle));
        assert!(verified(pid, "node.exe", &owner, &mut buffer).is_none());
        let foreign = (owner.0.wrapping_add(1), owner.1);
        assert!(verified(pid, name, &foreign, &mut buffer).is_none());
        let mut different_user = owner;
        different_user.1[0] ^= 1;
        assert!(verified(pid, name, &different_user, &mut buffer).is_none());
    }
}
