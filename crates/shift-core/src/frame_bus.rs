//! One local, page-file backed ring per recording. No file, pipe commands or process handles.
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use windows::{
    Win32::{
        Foundation::*,
        System::{Memory::*, Performance::QueryPerformanceCounter},
    },
    core::{Error, HSTRING, Result},
};

pub const N: u64 = 8192;
pub const STARTING: u64 = 0;
pub const LIVE: u64 = 1;
pub const DENIED: u64 = 2;
pub const FAILED: u64 = 3;

#[repr(C)]
pub struct Bus {
    pub owner: AtomicU64,
    pub status: AtomicU64,
    pub heartbeat: AtomicU64,
    pub loss: AtomicU64,
    head: AtomicU64,
    cells: [Cell; N as usize],
}

#[repr(C)]
struct Cell {
    serial: AtomicU64,
    time: AtomicU64,
    stream: AtomicU64,
    duration_us: AtomicU64,
}
impl Bus {
    // Only the PresentMon reader publishes records. All cross-process fields
    // are atomic, including the serial checked on both sides of a possible wrap.
    pub fn publish(&self, time: u64, pid: u32, chain: u32, duration_us: u64) {
        let n = self.head.load(SeqCst).wrapping_add(1);
        let c = &self.cells[(n % N) as usize];
        c.serial.store(0, SeqCst);
        c.time.store(time, SeqCst);
        c.duration_us.store(duration_us, SeqCst);
        c.stream.store((pid as u64) << 32 | chain as u64, SeqCst);
        c.serial.store(n, SeqCst);
        self.head.store(n, SeqCst);
    }
    pub fn drain(&self, cursor: &mut u64, mut take: impl FnMut(u64, u32, u32, u64)) -> bool {
        let end = self.head.load(SeqCst);
        let prev = std::mem::replace(cursor, end);
        if end.wrapping_sub(prev) > N || end < prev {
            return false;
        }
        for i in prev..end {
            let n = i + 1;
            let c = &self.cells[(n % N) as usize];
            if c.serial.load(SeqCst) != n {
                return false;
            }
            let t = c.time.load(SeqCst);
            let us = c.duration_us.load(SeqCst);
            let s = c.stream.load(SeqCst);
            if c.serial.load(SeqCst) != n {
                return false;
            }
            take(t, (s >> 32) as u32, s as u32, us);
        }
        true
    }
}
pub fn ticks() -> u64 {
    let mut t = 0;
    // SAFETY: writable counter, only read on return.
    unsafe {
        let _ = QueryPerformanceCounter(&mut t);
    }
    t as u64
}
pub struct Mapping(MEMORY_MAPPED_VIEW_ADDRESS, HANDLE);
impl Mapping {
    pub fn new(key: u64, create: bool) -> Result<Self> {
        let name = HSTRING::from(format!("Local\\ShiftFPS-v2-{key}"));
        let size = size_of::<Bus>();
        // SAFETY: fixed-size, page-aligned mapping. A fresh section is zero-filled;
        // opening an undersized object fails. View lifetime is owned by Mapping.
        unsafe {
            let h = if create {
                let handle = CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    None,
                    PAGE_READWRITE,
                    0,
                    size as u32,
                    &name,
                )?;
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(handle);
                    return Err(Error::from_hresult(E_FAIL));
                }
                handle
            } else {
                OpenFileMappingW(FILE_MAP_WRITE.0, false, &name)?
            };
            let view = MapViewOfFile(h, FILE_MAP_WRITE, 0, 0, size);
            if view.Value.is_null() {
                let e = Error::from_win32();
                let _ = CloseHandle(h);
                return Err(e);
            }
            Ok(Self(view, h))
        }
    }
    pub fn bus(&self) -> &Bus {
        // SAFETY: only aligned atomic integers, no references stored in the mapping.
        unsafe { &*self.0.Value.cast::<Bus>() }
    }
}
impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: view stays valid until the last borrow ends.
        unsafe {
            let _ = UnmapViewOfFile(self.0);
            let _ = CloseHandle(self.1);
        }
    }
}
#[test]
fn bounded_cross_view() {
    let id = ticks();
    let a = Mapping::new(id, true).unwrap();
    let b = Mapping::new(id, false).unwrap();
    let mut cursor = 0;
    b.bus().publish(13, 42, 7, 8200);
    let mut events = vec![];
    assert!(
        a.bus()
            .drain(&mut cursor, |t, p, s, d| events.push((t, p, s, d)))
    );
    assert_eq!(events, [(13, 42, 7, 8200)]);
    for i in 0..=N {
        b.bus().publish(i, 3, 4, 12000)
    }
    assert!(!a.bus().drain(&mut cursor, |_, _, _, _| panic!()));
}
