#![windows_subsystem = "windows"]
//! Short-lived, single-provider ETW reader. No game handles or arbitrary commands.
use shift_core::frame_bus::*;
use std::{
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    time::{Duration, Instant},
};
use windows::{
    Win32::{Foundation::*, System::Diagnostics::Etw::*},
    core::{GUID, HSTRING, PCWSTR, PWSTR},
};
const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);

fn decode(bytes: &[u8], small: bool) -> Option<u32> {
    let n = if small { 4 } else { 8 };
    if *bytes.get(n)? & 1 != 0 {
        return None;
    } // DXGI_PRESENT_TEST
    // Mix the swap chain identity, never send a pointer to the client.
    Some(
        bytes[..n]
            .iter()
            .fold(2166136261u32, |x, b| (x ^ *b as u32).wrapping_mul(16777619)),
    )
}

unsafe extern "system" fn event(p: *mut EVENT_RECORD) {
    // SAFETY: ProcessTrace owns the record and payload for this callback.
    // The scoped reader completes before the shared view is released.
    unsafe {
        let r = &*p;
        let h = &r.EventHeader;
        if h.ProviderId != DXGI
            || h.EventDescriptor.Id != 42
            || r.UserData.is_null()
            || r.UserContext.is_null()
        {
            return;
        }
        let data = std::slice::from_raw_parts(r.UserData.cast::<u8>(), r.UserDataLength as usize);
        if let Some(stream) = decode(data, h.Flags & 0x20 != 0) {
            (*r.UserContext.cast::<Bus>()).publish(h.TimeStamp as u64, h.ProcessId, stream);
        }
    }
}

#[repr(C)]
struct Props {
    p: EVENT_TRACE_PROPERTIES,
    name: [u16; 128],
}
struct Trace {
    h: CONTROLTRACE_HANDLE,
    props: Box<Props>,
}
impl Trace {
    fn start(name: &HSTRING) -> Result<Self, WIN32_ERROR> {
        let mut props = Box::new(Props {
            p: Default::default(),
            name: [0; 128],
        });
        let p = &mut props.p;
        p.Wnode.BufferSize = size_of::<Props>() as u32;
        p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        p.Wnode.ClientContext = 1; // QPC
        p.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
        p.BufferSize = 32;
        p.MinimumBuffers = 4;
        p.MaximumBuffers = 16;
        p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING;
        p.FlushTimer = 1;
        let mut h = CONTROLTRACE_HANDLE::default();
        // SAFETY: contiguous output with space for the fixed-size logger name.
        let result = unsafe { StartTraceW(&mut h, name, p) };
        if result != ERROR_SUCCESS {
            return Err(result);
        }
        let trace = Self { h, props };
        // SAFETY: this trace is live and the provider GUID is static.
        let enabled = unsafe {
            EnableTraceEx2(
                h,
                &DXGI,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                5,
                2,
                0,
                1500,
                None,
            )
        };
        if enabled != ERROR_SUCCESS {
            return Err(enabled);
        }
        Ok(trace)
    }
    fn control(&mut self, op: EVENT_TRACE_CONTROL) -> WIN32_ERROR {
        // SAFETY: owned session only, never stop or modify a trace by name.
        unsafe { ControlTraceW(self.h, PCWSTR::null(), &mut self.props.p, op) }
    }
}
impl Drop for Trace {
    fn drop(&mut self) {
        let _ = self.control(EVENT_TRACE_CONTROL_STOP);
    }
}

fn run(bus: &Bus, key: u64) -> Result<(), WIN32_ERROR> {
    let name = HSTRING::from(format!("ShiftApp.DXGI.{key}"));
    let mut trace = Trace::start(&name)?;
    let mut log = EVENT_TRACE_LOGFILEW {
        LoggerName: PWSTR(name.as_ptr().cast_mut()),
        Anonymous1: EVENT_TRACE_LOGFILEW_0 {
            ProcessTraceMode: PROCESS_TRACE_MODE_EVENT_RECORD
                | PROCESS_TRACE_MODE_RAW_TIMESTAMP
                | PROCESS_TRACE_MODE_REAL_TIME,
        },
        Anonymous2: EVENT_TRACE_LOGFILEW_1 {
            EventRecordCallback: Some(event),
        },
        Context: std::ptr::from_ref(bus).cast_mut().cast(),
        ..Default::default()
    };
    // SAFETY: name, context and callback outlive ProcessTrace.
    let reader = unsafe { OpenTraceW(&mut log) };
    if reader.Value == u64::MAX {
        return Err(ERROR_INVALID_HANDLE);
    }
    let done = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            // SAFETY: only this thread consumes the live handle.
            let _ = unsafe { ProcessTrace(&[reader], None, None) };
            done.store(true, SeqCst);
        });
        let mut beat = bus.owner.load(SeqCst);
        let mut since = Instant::now();
        bus.heartbeat.store(ticks(), SeqCst);
        bus.status.store(LIVE, SeqCst);
        while beat != 0 && !done.load(SeqCst) && since.elapsed() < Duration::from_secs(20) {
            bus.heartbeat.store(ticks(), SeqCst);
            std::thread::sleep(Duration::from_millis(350));
            let next = bus.owner.load(SeqCst);
            if next != beat {
                beat = next;
                since = Instant::now()
            }
            if trace.control(EVENT_TRACE_CONTROL_FLUSH) != ERROR_SUCCESS {
                break;
            }
            let p = &trace.props.p;
            bus.loss
                .store(p.EventsLost as u64 + p.RealTimeBuffersLost as u64, SeqCst);
        }
        drop(trace);
        // SAFETY: CloseTrace allows a real-time consumer to finish pending buffers.
        let _ = unsafe { CloseTrace(reader) };
    });
    Ok(())
}

fn main() {
    let Some(key) = std::env::args().nth(1).and_then(|s| s.parse::<u64>().ok()) else {
        return;
    };
    let Ok(view) = Mapping::new(key, false) else {
        return;
    };
    let bus = view.bus();
    if bus.owner.load(SeqCst) == 0 {
        return;
    }
    // A second consent prompt must not take ownership of an active recording.
    if bus
        .status
        .fetch_update(SeqCst, SeqCst, |s| {
            matches!(s, STARTING | DENIED).then_some(4)
        })
        .is_err()
    {
        return;
    }
    let status = match run(bus, key) {
        Err(ERROR_ACCESS_DENIED | ERROR_PRIVILEGE_NOT_HELD) => DENIED,
        _ => FAILED,
    };
    bus.status.store(status, SeqCst);
}

#[test]
fn callback_ignores_test_presents_and_other_providers() {
    let view = Mapping::new(ticks(), true).unwrap();
    let mut data = [0u8; 16];
    let mut probe = data;
    probe[8] = 1;
    let mut record = EVENT_RECORD {
        UserData: data.as_mut_ptr().cast(),
        UserDataLength: 16,
        UserContext: std::ptr::from_ref(view.bus()).cast_mut().cast(),
        ..Default::default()
    };
    record.EventHeader.ProcessId = 41;
    record.EventHeader.TimeStamp = 77;
    record.EventHeader.EventDescriptor.Id = 42;
    // SAFETY: payload and bus remain live throughout this synchronous fixture.
    unsafe {
        event(&mut record);
        record.EventHeader.ProviderId = DXGI;
        record.UserData = probe.as_mut_ptr().cast();
        event(&mut record);
        record.UserData = data.as_mut_ptr().cast();
        event(&mut record);
    }
    let mut seen = vec![];
    assert!(
        view.bus()
            .drain(&mut 0, |time, pid, _| seen.push((time, pid)))
    );
    assert_eq!(seen, [(77, 41)]);
}

#[test]
fn present_filter() {
    let mut payload = [0u8; 16];
    payload[8] = 1;
    assert!(decode(&payload, false).is_none());
    assert!(decode(&payload, true).is_some());
    assert!(decode(&payload[..3], true).is_none());
}
