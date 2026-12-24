use super::{Item, TIMER, paint, window, with_surface};
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

const LEAVE: u32 = 0x02a3; // WM_MOUSELEAVE

pub(super) fn redraw(hwnd: HWND) {
    // SAFETY: invalidating this window only schedules a paint, with no retained data.
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub(super) fn hide(hwnd: HWND) {
    let shown = with_surface(|s| {
        s.pressed = None;
        std::mem::take(&mut s.visible).then_some(s.test)
    })
    .flatten();
    let Some(test) = shown else { return };
    // SAFETY: release only this window's capture and timer. The marker is not a pointer.
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER);
        if GetCapture() == hwnd {
            let _ = ReleaseCapture();
        }
        let _ = ShowWindow(hwnd, SW_HIDE);
        if test {
            let _ = RemovePropW(hwnd, w!("ShiftApp.Painted"));
        }
    }
}

fn activate(hwnd: HWND, item: Item) {
    if item == Item::Close {
        hide(hwnd);
        return;
    }
    let owner = with_surface(|s| {
        if !s.visible || s.request.is_some() || !s.view.enabled(item) {
            return None;
        }
        if matches!(item, Item::Awake | Item::Timer(_)) {
            s.view.use_timer(item, &s.dashboard);
            return None;
        }
        s.request = Some(item);
        Some(s.owner)
    })
    .flatten();
    if let Some(owner) = owner {
        if !matches!(item, Item::Work | Item::Game | Item::Projects | Item::Group) {
            hide(hwnd)
        }
        // SAFETY: only notify the hidden owner. No pointer or command ID crosses the queue.
        unsafe {
            let _ = PostMessageW(Some(owner), window::PANEL_ACTION, WPARAM(0), LPARAM(0));
        }
    } else {
        redraw(hwnd);
    }
}

fn key(hwnd: HWND, code: u16) {
    if with_surface(|s| s.visible && s.view.timer_key(code)) == Some(true) {
        redraw(hwnd);
        return;
    }
    if code == VK_ESCAPE.0 {
        hide(hwnd);
        return;
    }
    // SAFETY: only read keyboard state for this thread.
    let backward =
        code == VK_UP.0 || (code == VK_TAB.0 && unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0);
    let action = with_surface(|s| {
        let v = &mut s.view;
        if !s.visible {
            return None;
        }
        let item = match VIRTUAL_KEY(code) {
            VK_HOME | VK_LEFT => Item::Work,
            VK_RIGHT => Item::Game,
            VK_END => Item::Close,
            VK_TAB | VK_UP | VK_DOWN => v.advance(backward)?,
            VK_RETURN | VK_SPACE => {
                use super::timer::Key::{Apply, Clock};
                return v.focus.map(|i| {
                    if i == Item::Timer(Clock) {
                        Item::Timer(Apply)
                    } else {
                        i
                    }
                });
            }
            _ => return None,
        };
        if v.enabled(item) {
            v.focus = Some(item);
            v.hover = None;
        }
        None
    })
    .flatten();
    if let Some(item) = action {
        activate(hwnd, item)
    } else {
        redraw(hwnd)
    }
}

fn mouse(hwnd: HWND, msg: u32, l: LPARAM) {
    let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
    let hit = with_surface(|s| s.view.hit(x, y)).flatten();
    // SAFETY: capture, tracking and release are confined to this live popup.
    unsafe {
        match msg {
            WM_MOUSEMOVE => {
                let mut tracking = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    ..Default::default()
                };
                let _ = TrackMouseEvent(&mut tracking);
                if with_surface(|s| {
                    let changed = s.view.hover != hit;
                    s.view.hover = hit;
                    if changed {
                        s.view.focus = None
                    }
                    changed
                }) == Some(true)
                {
                    redraw(hwnd)
                }
            }
            WM_LBUTTONDOWN => {
                with_surface(|s| s.pressed = hit);
                if hit.is_some() {
                    let _ = SetCapture(hwnd);
                }
            }
            WM_LBUTTONUP => {
                let pressed = with_surface(|s| s.pressed.take()).flatten();
                if GetCapture() == hwnd {
                    let _ = ReleaseCapture();
                }
                if let Some(item) = pressed.filter(|i| Some(*i) == hit) {
                    activate(hwnd, item)
                }
            }
            _ => {}
        }
    }
}

fn draw(dc: HDC) -> bool {
    let view = with_surface(|s| s.view.clone());
    !dc.is_invalid() && view.is_some_and(|view| paint::draw(dc, &view))
}

fn paint_window(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: BeginPaint supplies a client DC, returned to EndPaint here.
    // Flush before publishing the first-frame marker to the isolated probe.
    unsafe {
        let dc = BeginPaint(hwnd, &mut ps);
        let drawn = draw(dc);
        let _ = EndPaint(hwnd, &ps);
        if drawn
            && with_surface(|s| {
                let first = !s.painted && s.visible;
                s.painted = s.visible;
                first && s.test
            }) == Some(true)
        {
            let _ = GdiFlush();
            let _ = SetPropW(hwnd, w!("ShiftApp.Painted"), Some(HANDLE(hwnd.0)));
        }
    }
}

pub(super) unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => paint_window(hwnd),
        WM_PRINTCLIENT | WM_PRINT if with_surface(|s| s.test && s.visible) == Some(true) => {
            // WM_PRINTCLIENT lends the caller's DC for this synchronous paint.
            let ok = draw(HDC(w.0 as *mut _));
            // SAFETY: finish all writes before returning the borrowed DC.
            unsafe {
                let _ = GdiFlush();
            }
            return LRESULT(ok as isize);
        }
        WM_KEYDOWN => key(hwnd, w.0 as u16),
        WM_MOUSEMOVE | WM_LBUTTONUP | WM_LBUTTONDOWN => mouse(hwnd, msg, l),
        WM_CAPTURECHANGED => {
            with_surface(|s| s.pressed = None);
        }
        LEAVE => {
            with_surface(|s| s.view.hover = None);
            redraw(hwnd)
        }
        WM_CLOSE | WM_DPICHANGED | WM_DISPLAYCHANGE | WM_CANCELMODE => hide(hwnd),
        WM_ACTIVATE if w.0 & 0xffff == WA_INACTIVE as usize => hide(hwnd),
        WM_TIMER if w.0 == TIMER => {
            if with_surface(|s| {
                if !s.visible {
                    return false;
                }
                let readings = s.meters.sample();
                let status = s.dashboard.awake();
                let changed = readings != (s.view.cpu, s.view.ram) || status != s.view.timer.status;
                s.view.timer.status = status;
                (s.view.cpu, s.view.ram) = readings;
                changed
            }) == Some(true)
            {
                redraw(hwnd)
            }
        }
        // SAFETY: unchanged window messages are forwarded to the default procedure.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    LRESULT(0)
}
