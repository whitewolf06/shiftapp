//! Windows signals wake the local runner once when its queue state changes.
use super::channel;
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use windows::{
    Win32::{
        Foundation::{
            ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, HANDLE, SetLastError, WAIT_OBJECT_0,
        },
        System::Threading::{
            CreateEventW, EVENT_MODIFY_STATE, OpenEventW, OpenProcess, PROCESS_SYNCHRONIZE,
            SetEvent, WaitForMultipleObjects, WaitForSingleObject,
        },
    },
    core::HSTRING,
};

pub const WAIT_MILLIS: u32 = 30 * 60 * 1000;

fn name(owner: &str) -> io::Result<HSTRING> {
    if owner.len() != 32 || !owner.bytes().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(io::Error::other("invalid priority runner"));
    }
    Ok(HSTRING::from(format!(r"Local\ShiftApp-Queue-{owner}")))
}

pub struct Signal(OwnedHandle);
impl Signal {
    pub fn create() -> io::Result<(String, Self)> {
        let owner = channel::identifier()?;
        // SAFETY: CreateEventW returns an owned, non-inheritable, auto-reset event.
        unsafe {
            SetLastError(ERROR_SUCCESS);
            let raw = CreateEventW(None, false, false, &name(&owner)?).map_err(io::Error::other)?;
            let existed = GetLastError() == ERROR_ALREADY_EXISTS;
            let signal = Self(OwnedHandle::from_raw_handle(raw.0));
            if existed {
                return Err(io::Error::other("priority event already exists"));
            }
            Ok((owner, signal))
        }
    }
    pub(super) fn open(owner: &str) -> io::Result<Self> {
        // SAFETY: channel peers name their local event. Only signal permission is requested.
        let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &name(owner)?) }
            .map_err(io::Error::other)?;
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(event.0) }))
    }
    pub(super) fn wake(&self) {
        // SAFETY: the handle stays valid throughout SetEvent.
        let _ = unsafe { SetEvent(self.raw()) };
    }
    pub fn wait(&self, core: &ProcessWatch) -> io::Result<()> {
        let handles = [core.raw(), self.raw()];
        // SAFETY: both handles live throughout the wait.
        let wait = unsafe { WaitForMultipleObjects(&handles, false, WAIT_MILLIS + 5_000) };
        if wait.0 == WAIT_OBJECT_0.0 + 1 {
            Ok(())
        } else if wait == WAIT_OBJECT_0 {
            Err(io::Error::other("ShiftApp closed before the build started"))
        } else {
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "priority build wait ended",
            ))
        }
    }
    fn raw(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
}

pub struct ProcessWatch(OwnedHandle);
impl ProcessWatch {
    pub fn open(pid: u32) -> io::Result<Self> {
        // SAFETY: the process is only observed for exit.
        let raw =
            unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.map_err(io::Error::other)?;
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(raw.0) }))
    }
    pub(super) fn exited(&self) -> bool {
        // SAFETY: a zero-time wait on this owned process handle only observes its state.
        unsafe { WaitForSingleObject(self.raw(), 0) == WAIT_OBJECT_0 }
    }
    fn raw(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
}
