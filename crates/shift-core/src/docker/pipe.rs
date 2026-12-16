//! One bounded exchange with Docker Desktop's local Linux named pipe.
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_PIPE_BUSY, GENERIC_READ,
            GENERIC_WRITE, HANDLE, WAIT_OBJECT_0,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_MODE, OPEN_EXISTING, ReadFile,
            SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
        },
        System::{
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
            Pipes::WaitNamedPipeW,
            Threading::{CreateEventW, ResetEvent, WaitForSingleObject},
        },
    },
    core::{PCWSTR, w},
};

const PIPE: PCWSTR = w!(r"\\.\pipe\dockerDesktopLinuxEngine");
const TIMEOUT: Duration = Duration::from_secs(3);
const MAX_BYTES: usize = 8 * 1024 * 1024;
const LATE: &str = "Docker не ответил за 3 секунды. Проверь состояние контейнеров.";
const UNAVAILABLE: &str = "Проверь, запущен ли Docker Desktop в режиме Linux.";
const IO_ERROR: &str = "Не удалось передать данные через локальный канал Docker.";

struct Owned(HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: only constructed from newly opened handles. All outstanding
        // operations finish (or drain after cancellation) before the owner drops.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn remaining(deadline: Instant) -> u32 {
    deadline
        .saturating_duration_since(Instant::now())
        .as_millis() as u32
}

fn connect(deadline: Instant) -> Result<Owned, String> {
    while remaining(deadline) > 0 {
        // SAFETY: static local endpoint, no borrowed security descriptors or
        // template file. Identification prevents the server impersonating us.
        let result = unsafe {
            CreateFileW(
                PIPE,
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_MODE(0),
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                None,
            )
        };
        match result {
            Ok(handle) => return Ok(Owned(handle)),
            Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() => {
                // Zero means the *server's* default timeout for WaitNamedPipe.
                let left = remaining(deadline);
                // SAFETY: PIPE is terminated and left cannot be INFINITE.
                if left == 0 || !unsafe { WaitNamedPipeW(PIPE, left) }.as_bool() {
                    return Err(LATE.into());
                }
            }
            Err(_) => return Err(UNAVAILABLE.into()),
        }
    }
    Err(LATE.into())
}

struct Pipe {
    file: Owned,
    event: Owned,
    deadline: Instant,
}

enum Operation<'a> {
    Send(&'a [u8]),
    Receive(&'a mut [u8]),
}

impl Pipe {
    fn transfer(&self, op: Operation<'_>) -> Result<usize, String> {
        if remaining(self.deadline) == 0 {
            return Err(LATE.into());
        }
        let file = self.file.0;
        let event = self.event.0;
        let mut state = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        let receiving = matches!(op, Operation::Receive(_));
        let mut done = 0;
        // SAFETY: the client serializes transfers. The local OVERLAPPED, its
        // event, and the caller's bounded slice stay alive in this call until
        // completion. No buffer is inspected or reused while I/O is pending.
        let start = unsafe {
            ResetEvent(event).map_err(|_| IO_ERROR)?;
            match op {
                Operation::Send(buf) => WriteFile(file, Some(buf), None, Some(&raw mut state)),
                Operation::Receive(buf) => ReadFile(file, Some(buf), None, Some(&raw mut state)),
            }
        };
        match start {
            Ok(()) => {}
            Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                // SAFETY: only this operation signals the manual-reset event.
                let wait = unsafe { WaitForSingleObject(event, remaining(self.deadline)) };
                if wait != WAIT_OBJECT_0 {
                    // SAFETY: cancellation can race normal completion. Always
                    // drain this exact operation before releasing either buffer.
                    unsafe {
                        let _ = CancelIoEx(file, Some(&raw const state));
                        let _ = GetOverlappedResult(file, &raw const state, &mut done, true);
                    }
                    return Err(LATE.into());
                }
            }
            Err(e) if receiving && e.code() == ERROR_BROKEN_PIPE.to_hresult() => return Ok(0),
            Err(_) => return Err(IO_ERROR.into()),
        }
        // SAFETY: completion was synchronous or the event was signaled.
        match unsafe { GetOverlappedResult(file, &raw const state, &mut done, false) } {
            Ok(()) => Ok(done as usize),
            Err(e) if receiving && e.code() == ERROR_BROKEN_PIPE.to_hresult() => Ok(0),
            Err(_) => Err(IO_ERROR.into()),
        }
    }
}

pub(super) fn exchange(mut request: &[u8], limit: Option<Instant>) -> Result<Vec<u8>, String> {
    if request.is_empty() || request.len() > MAX_BYTES {
        return Err(IO_ERROR.into());
    }
    let normal = Instant::now() + TIMEOUT;
    let deadline = normal.min(limit.unwrap_or(normal));
    let file = connect(deadline)?;
    // SAFETY: anonymous manual-reset event, no inherited handle or external name.
    let event = Owned(unsafe { CreateEventW(None, true, false, None) }.map_err(|_| IO_ERROR)?);
    let pipe = Pipe {
        file,
        event,
        deadline,
    };
    while !request.is_empty() {
        let written = pipe.transfer(Operation::Send(request))?;
        if written == 0 {
            return Err(IO_ERROR.into());
        }
        request = request.get(written..).ok_or(IO_ERROR)?;
    }
    let mut response = Vec::new();
    let mut block = [0u8; 32768];
    loop {
        let read = pipe.transfer(Operation::Receive(&mut block))?;
        if read == 0 {
            return Ok(response);
        }
        if read > MAX_BYTES - response.len() {
            return Err("Ответ Docker больше 8 МиБ.".into());
        }
        response.extend_from_slice(block.get(..read).ok_or(IO_ERROR)?);
    }
}
