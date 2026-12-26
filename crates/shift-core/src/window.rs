mod probe;
pub(crate) use probe::Probe;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::{Error, HSTRING, w},
};

pub const REPLY: u32 = WM_APP + 2;
pub const CLOSE: u32 = WM_APP + 3;
pub const EXPLORER: u32 = WM_APP + 4;
pub const TRAY_EVENT: u32 = WM_APP + 5;
pub const PANEL_ACTION: u32 = WM_APP + 6;
pub const UI_REQUEST: u32 = WM_APP + 7;
pub const PRESSURE: u32 = WM_APP + 8;
pub const PROBE: u32 = WM_APP + 9;
pub const SHOW_DIAGNOSTICS: u32 = WM_APP + 10;
pub const GUARD_SAVE: u32 = WM_APP + 11;
pub const SUSPEND: u32 = WM_APP + 12;
pub const WORK_LAG: u32 = WM_APP + 13;
pub const QUEUE_RESULT: u32 = WM_APP + 14;
static TASKBAR: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: this callback runs only on the thread owning hwnd. Post instead of
    // borrowing application state across nested Win32 dispatch.
    unsafe {
        if msg == PROBE {
            probe::acknowledge(w.0);
            return LRESULT(0);
        }
        // The shell may send the notification directly to the window procedure.
        // Normalize both sent and queued callbacks into one queued menu event.
        if msg == crate::tray::CALLBACK {
            let _ = PostMessageW(Some(hwnd), TRAY_EVENT, w, l);
            return LRESULT(0);
        }
        if msg == WM_CLOSE || (msg == WM_ENDSESSION && w.0 != 0) {
            let _ = PostMessageW(Some(hwnd), CLOSE, WPARAM(0), LPARAM(0));
            return LRESULT(0);
        }
        if msg == WM_POWERBROADCAST && w.0 == PBT_APMSUSPEND as usize {
            let _ = PostMessageW(Some(hwnd), SUSPEND, WPARAM(0), LPARAM(0));
            return LRESULT(1);
        }
        if msg != 0 && msg == TASKBAR.load(Ordering::Relaxed) {
            let _ = PostMessageW(Some(hwnd), EXPLORER, WPARAM(0), LPARAM(0));
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}

pub struct Window(pub HWND);

impl Window {
    pub fn create() -> Result<Self, String> {
        // SAFETY: the executable and static UTF-16 class name live for the
        // process lifetime. This hidden top-level window receives shell broadcasts.
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None).map_err(|e| e.to_string())?.0);
            let class = WNDCLASSW {
                hInstance: instance,
                lpszClassName: w!("ShiftApp.Core"),
                lpfnWndProc: Some(proc),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(Error::from_win32().to_string());
            }
            TASKBAR.store(
                RegisterWindowMessageW(w!("TaskbarCreated")),
                Ordering::Relaxed,
            );
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.lpszClassName,
                w!("ShiftApp"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )
            .map(Self)
            .map_err(|e| e.to_string())
        }
    }
    pub fn dispatch(
        &self,
        mut handle: impl FnMut(&MSG) -> Result<bool, String>,
    ) -> Result<(), String> {
        let mut msg = MSG::default();
        loop {
            // SAFETY: the stack message buffer lives across the whole dispatch.
            match unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 {
                -1 => return Err(Error::from_win32().to_string()),
                0 => return Ok(()),
                _ => {}
            }
            if msg.hwnd == self.0 && handle(&msg)? {
                return Ok(());
            }
            // SAFETY: messages are dispatched on the thread that fetched them.
            unsafe {
                DispatchMessageW(&msg);
            }
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: sole owner on the UI thread, after tray and worker teardown.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

pub fn wake(address: isize) -> bool {
    notify(address, REPLY)
}

pub fn notify(address: isize, message: u32) -> bool {
    notify_value(address, message, 0, 0)
}

pub fn notify_value(address: isize, message: u32, low: usize, high: isize) -> bool {
    // SAFETY: only an integer is transferred to the window thread.
    unsafe {
        PostMessageW(
            Some(HWND(address as *mut _)),
            message,
            WPARAM(low),
            LPARAM(high),
        )
        .is_ok()
    }
}

pub fn error(text: &str) {
    // SAFETY: owned message is live until the synchronous call returns.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            w!("ShiftApp"),
            MB_OK | MB_ICONWARNING,
        );
    }
}
