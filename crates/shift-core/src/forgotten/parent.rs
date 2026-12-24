use windows::{
    Win32::{
        Foundation::{ERROR_INVALID_PARAMETER, FILETIME, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            WaitForSingleObject,
        },
    },
    core::Owned,
};

/// Lack of permission to query a parent is not evidence that it exited.
pub(super) fn missing(pid: u32, child_creation: u64) -> bool {
    if pid <= 4 {
        return false;
    }
    // SAFETY: OpenProcess takes value arguments and a success gives us one owned handle.
    let handle = match unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            pid,
        )
    } {
        // SAFETY: only this owner closes the non-inheritable handle.
        Ok(raw) => unsafe { Owned::new(raw) },
        Err(error) => return error.code() == ERROR_INVALID_PARAMETER.to_hresult(),
    };
    // SAFETY: the owned handle has SYNCHRONIZE rights and timeout zero never waits.
    match unsafe { WaitForSingleObject(*handle, 0) } {
        WAIT_OBJECT_0 => return true,
        WAIT_TIMEOUT => {}
        _ => return false,
    }
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: independent writable buffers and the handle outlive this call.
    if unsafe { GetProcessTimes(*handle, created, exited, kernel, user) }.is_err() {
        return false;
    }
    let parent_creation =
        (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    parent_creation > child_creation
}

#[cfg(test)]
mod tests {
    #[test]
    fn live_parent_and_recycled_pid_are_different() {
        assert!(!super::missing(0, 123));
        assert!(!super::missing(std::process::id(), u64::MAX));
        assert!(super::missing(std::process::id(), 1));
    }
}
