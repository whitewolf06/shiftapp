//! Read the current directory, or briefly classify a command in a selected project.
//! The native layout is not a stable Win32 contract. Reject unsupported layouts and
//! inaccessible processes instead of guessing a project from the executable name.
use std::{mem::offset_of, path::PathBuf};
use windows::{
    Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation},
    Win32::{
        Foundation::{FILETIME, HANDLE, UNICODE_STRING},
        System::{
            Diagnostics::Debug::ReadProcessMemory,
            Threading::{
                GetProcessTimes, IsWow64Process, OpenProcess, PEB, PROCESS_BASIC_INFORMATION,
                PROCESS_QUERY_INFORMATION, PROCESS_VM_READ, RTL_USER_PROCESS_PARAMETERS,
            },
        },
    },
    core::{BOOL, Owned},
};

fn copy(handle: HANDLE, address: usize, dest: &mut [u8]) -> Option<()> {
    if address == 0 {
        return None;
    }
    address.checked_add(dest.len())?;
    let mut count = 0;
    // SAFETY: Windows validates the foreign address. We never dereference it
    // locally. The only output is a live, bounded byte slice and the byte count.
    unsafe {
        ReadProcessMemory(
            handle,
            address as *const _,
            dest.as_mut_ptr().cast(),
            dest.len(),
            Some(&mut count),
        )
        .ok()?;
    }
    (count == dest.len()).then_some(())
}

fn unicode(handle: HANDLE, descriptor: usize) -> Option<String> {
    let mut raw = [0; size_of::<UNICODE_STRING>()];
    copy(handle, descriptor, &mut raw)?;
    let len = u16::from_le_bytes([raw[0], raw[1]]);
    let capacity = u16::from_le_bytes([raw[2], raw[3]]);
    if len < 6 || !len.is_multiple_of(2) || len > capacity {
        return None;
    }
    let start = offset_of!(UNICODE_STRING, Buffer);
    let buffer = usize::from_le_bytes(raw[start..].try_into().ok()?);
    let mut bytes = vec![0; usize::from(len)];
    copy(handle, buffer, &mut bytes)?;
    // Avoid mixing a directory length from one snapshot with a later path.
    let mut after = [0; size_of::<UNICODE_STRING>()];
    copy(handle, descriptor, &mut after)?;
    if after != raw {
        return None;
    }
    let chars: Vec<_> = bytes
        .chunks_exact(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect();
    let path = String::from_utf16(&chars).ok()?;
    if path.contains('\0') {
        return None;
    }
    Some(path)
}

pub(super) fn read(pid: u32, creation: u64) -> Option<PathBuf> {
    // Native 64-bit CurrentDirectory.DosPath follows the console and three standard handles.
    let offset = offset_of!(RTL_USER_PROCESS_PARAMETERS, Reserved2) + 5 * size_of::<usize>();
    let path = PathBuf::from(field(pid, creation, offset)?);
    path.is_absolute().then_some(path)
}

pub(super) fn task(pid: u32, creation: u64, name: &str) -> Option<bool> {
    let text = field(
        pid,
        creation,
        offset_of!(RTL_USER_PROCESS_PARAMETERS, CommandLine),
    )?;
    Some(super::task::matches(name, &text))
}

fn field(pid: u32, creation: u64, offset: usize) -> Option<String> {
    // SAFETY: a fresh non-inheritable query/read handle is released by its sole owner.
    let process = unsafe {
        Owned::new(OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid).ok()?)
    };
    let mut wow = BOOL::default();
    let mut times = [FILETIME::default(); 4];
    let [start, exit, kernel, user] = &mut times;
    let mut info = PROCESS_BASIC_INFORMATION::default();
    let mut returned = 0;
    let size = size_of::<PROCESS_BASIC_INFORMATION>() as u32;
    // SAFETY: each output is an independent aligned stack value of the API's
    // designated type. The process handle stays live across all calls.
    unsafe {
        GetProcessTimes(*process, start, exit, kernel, user).ok()?;
        if ((u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime)) != creation {
            return None;
        }
        IsWow64Process(*process, &mut wow).ok()?;
        if wow.as_bool() || !cfg!(target_pointer_width = "64") {
            return None;
        }
        NtQueryInformationProcess(
            *process,
            ProcessBasicInformation,
            std::ptr::from_mut(&mut info).cast(),
            size,
            &mut returned,
        )
        .ok()
        .ok()?;
    }
    if returned != size || info.UniqueProcessId != pid as usize || info.PebBaseAddress.is_null() {
        return None;
    }
    let field = (info.PebBaseAddress as usize).checked_add(offset_of!(PEB, ProcessParameters))?;
    let mut ptr = [0; size_of::<usize>()];
    copy(*process, field, &mut ptr)?;
    let params = usize::from_le_bytes(ptr);
    unicode(*process, params.checked_add(offset)?)
}

#[cfg(all(test, target_pointer_width = "64"))]
mod tests {
    use super::*;

    #[test]
    fn reads_own_directory_only_with_the_expected_start_time() {
        let mut times = [FILETIME::default(); 4];
        let [start, exit, kernel, user] = &mut times;
        // SAFETY: the pseudo-handle belongs to this process and all outputs are live.
        unsafe {
            use windows::Win32::System::Threading::GetCurrentProcess;
            GetProcessTimes(GetCurrentProcess(), start, exit, kernel, user).unwrap();
        }
        let creation = (u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime);
        let pid = std::process::id();
        assert_eq!(
            read(pid, creation).unwrap(),
            std::env::current_dir().unwrap()
        );
        assert!(read(pid, creation + 1).is_none());
    }
}
