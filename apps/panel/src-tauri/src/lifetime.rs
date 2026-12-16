//! A private Windows job groups only shift-ui and its embedded runtime. It
//! cannot include the parent tray, a project process or an existing browser.
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::HANDLE,
        System::{JobObjects::*, Threading::GetCurrentProcess},
    },
    core::{Owned, Result},
};

pub fn begin() -> Result<Owned<HANDLE>> {
    // SAFETY: new unnamed job, non-inheritable handle. No external process
    // handle is accepted. The process joins before WebView2 starts.
    unsafe {
        let job = Owned::new(CreateJobObjectW(None, None)?);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            *job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )?;
        AssignProcessToJobObject(*job, GetCurrentProcess())?;
        Ok(job)
    }
}

pub fn finish(job: &Owned<HANDLE>) {
    // Allow normal runtime shutdown and profile flushing before the OS
    // releases the job on process exit, even when a utility stops replying.
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(1500) {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: the job outlives this synchronous call and the data buffer
        // matches the requested accounting information class.
        let ok = unsafe {
            QueryInformationJobObject(
                Some(**job),
                JobObjectBasicAccountingInformation,
                (&raw mut info).cast(),
                size_of_val(&info) as u32,
                None,
            )
        };
        if ok.is_err() || info.ActiveProcesses <= 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}
