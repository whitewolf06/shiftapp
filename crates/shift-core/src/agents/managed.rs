//! Each linked launch gets a new Windows job. Only the runner joins itself.
//! No PID supplied by a webview or MCP client is ever opened for modification.
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::Child,
};
use windows::{
    Win32::{
        Foundation::{
            ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, HANDLE, SetLastError, WAIT_OBJECT_0,
        },
        System::{JobObjects::*, SystemServices::*, Threading::*},
    },
    core::HSTRING,
};

fn name(id: &str) -> io::Result<HSTRING> {
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(io::Error::other("invalid job identifier"));
    }
    Ok(HSTRING::from(format!(r"Local\ShiftApp-Run-{id}")))
}

pub(super) struct Group {
    handle: OwnedHandle,
    pub rate: u32,
    pub lowest_rate: Option<u32>,
}

impl Group {
    pub fn create(id: &str) -> io::Result<Self> {
        let path = name(id)?;
        // SAFETY: CreateJobObjectW returns an owned non-inheritable handle.
        // Reject collisions before assigning any limits.
        unsafe {
            SetLastError(ERROR_SUCCESS);
            let raw = CreateJobObjectW(None, &path).map_err(io::Error::other)?;
            let existed = GetLastError() == ERROR_ALREADY_EXISTS;
            let handle = OwnedHandle::from_raw_handle(raw.0);
            if existed {
                return Err(io::Error::other("job already exists"));
            }
            Ok(Self {
                handle,
                rate: 0,
                lowest_rate: None,
            })
        }
    }

    fn raw(&self) -> HANDLE {
        HANDLE(self.handle.as_raw_handle())
    }

    pub fn running(&self) -> bool {
        self.active_processes() > 0
    }

    pub fn has_workload(&self) -> bool {
        // The first member is the waiting wrapper. Only its children do work.
        self.active_processes() > 1
    }

    fn active_processes(&self) -> u32 {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: the returned structure matches the requested information class.
        unsafe {
            if QueryInformationJobObject(
                Some(self.raw()),
                JobObjectBasicAccountingInformation,
                (&raw mut info).cast(),
                size_of_val(&info) as u32,
                None,
            )
            .is_ok()
            {
                info.ActiveProcesses
            } else {
                0
            }
        }
    }

    pub fn set(&mut self, rate: u32) -> io::Result<()> {
        if rate != self.rate {
            set_cpu(self.raw(), rate)?;
            self.rate = rate;
            if rate > 0 {
                self.lowest_rate = Some(self.lowest_rate.unwrap_or(rate).min(rate));
            }
        }
        Ok(())
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        let _ = self.set(0);
    }
}

fn set_cpu(job: HANDLE, rate: u32) -> io::Result<()> {
    let mut limit = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION::default();
    if rate > 0 {
        limit.ControlFlags =
            JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
        limit.Anonymous.CpuRate = rate;
    }
    // SAFETY: no other job attributes are set, the job never kills its children.
    unsafe {
        SetInformationJobObject(
            job,
            JobObjectCpuRateControlInformation,
            (&raw const limit).cast(),
            size_of_val(&limit) as u32,
        )
        .map_err(io::Error::other)
    }
}

pub struct Runner {
    job: OwnedHandle,
    core: OwnedHandle,
}

impl Runner {
    pub fn join(id: &str, core: u32) -> io::Result<Self> {
        let path = name(id)?;
        // SAFETY: the core is only observed for exit. The only process being
        // added to the assigned job is this dedicated wrapper before spawning.
        unsafe {
            let watch = OpenProcess(PROCESS_SYNCHRONIZE, false, core).map_err(io::Error::other)?;
            let core = OwnedHandle::from_raw_handle(watch.0);
            let raw = OpenJobObjectW(
                JOB_OBJECT_ASSIGN_PROCESS | JOB_OBJECT_SET_ATTRIBUTES,
                false,
                &path,
            )
            .map_err(io::Error::other)?;
            let job = OwnedHandle::from_raw_handle(raw.0);
            AssignProcessToJobObject(raw, GetCurrentProcess()).map_err(io::Error::other)?;
            Ok(Self { job, core })
        }
    }

    pub fn wait(self, mut child: Child) -> io::Result<i32> {
        // SAFETY: both source handles remain alive until the wait returns. If
        // the tray disappears, remove our cap without terminating the build.
        let handles = [
            HANDLE(child.as_raw_handle()),
            HANDLE(self.core.as_raw_handle()),
        ];
        if unsafe { WaitForMultipleObjects(&handles, false, INFINITE) } != WAIT_OBJECT_0 {
            let _ = set_cpu(HANDLE(self.job.as_raw_handle()), 0);
        }
        Ok(child.wait()?.code().unwrap_or(1))
    }
}
