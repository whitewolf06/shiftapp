use super::{HEIGHT, WIDTH};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT, WPARAM},
    Graphics::Gdi::*,
    UI::{HiDpi::*, Shell::*, WindowsAndMessaging::GetCursorPos},
};

#[derive(Debug)]
pub(crate) struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub dpi: u32,
}

fn place(work: RECT, at: POINT, dpi: u32) -> Placement {
    let area_w = (work.right - work.left).max(1);
    let area_h = (work.bottom - work.top).max(1);
    let dpi = (dpi as i32)
        .clamp(48, 768)
        .min(area_w * 96 / WIDTH)
        .min(area_h * 96 / HEIGHT)
        .max(1);
    let scale = |n| (n * dpi + 48) / 96;
    let (width, height, gap) = (scale(WIDTH), scale(HEIGHT), scale(12));
    let clamp = |at: i32, min: i32, max: i32| {
        let pad = gap.min((max - min) / 2).max(0);
        at.clamp(min + pad, (max - pad).max(min + pad))
    };
    let y = if at.y - height - gap < work.top {
        at.y + gap
    } else {
        at.y - height - gap
    };
    Placement {
        x: clamp(at.x - width / 2, work.left, work.right - width),
        y: clamp(y, work.top, work.bottom - height),
        width,
        height,
        dpi: dpi as u32,
    }
}

fn anchor(owner: HWND, pos: WPARAM) -> POINT {
    if pos.0 != 0 && pos.0 as u32 != u32::MAX {
        return POINT {
            x: pos.0 as i16 as i32,
            y: (pos.0 >> 16) as i16 as i32,
        };
    }
    let icon = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: owner,
        uID: 1,
        ..Default::default()
    };
    // SAFETY: the icon is registered on the live owner. Both output buffers are local.
    unsafe {
        if let Ok(r) = Shell_NotifyIconGetRect(&icon) {
            return POINT {
                x: (r.left + r.right) / 2,
                y: (r.top + r.bottom) / 2,
            };
        }
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        pt
    }
}

pub(super) fn locate(owner: HWND, pos: WPARAM) -> Option<Placement> {
    let at = anchor(owner, pos);
    let (work, dpi) = display(at)?;
    Some(place(work, at, dpi))
}

pub(crate) fn centered([w, h]: [i32; 2]) -> Option<Placement> {
    let mut at = POINT::default();
    // SAFETY: only the cursor position is read into a local POINT.
    unsafe {
        GetCursorPos(&mut at).ok()?;
    }
    let (area, dpi) = display(at)?;
    let (aw, ah) = (area.right - area.left, area.bottom - area.top);
    let dpi = (dpi as i32)
        .min(aw * 96 / w)
        .min(ah * 96 / h)
        .clamp(48, 384) as u32;
    let [width, height] = [w, h].map(|v| super::relief::px(dpi, v));
    Some(Placement {
        x: area.left + (aw - width) / 2,
        y: area.top + (ah - height) / 2,
        width,
        height,
        dpi,
    })
}

fn display(at: POINT) -> Option<(RECT, u32)> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: monitor is queried synchronously. The outputs have the exact documented sizes.
    unsafe {
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let (mut x, mut y) = (0, 0);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_err() {
            x = GetDpiForSystem()
        }
        Some((info.rcWork, x))
    }
}

pub(crate) fn shape(hwnd: HWND, p: &Placement) -> bool {
    let diameter = (32 * p.dpi as i32 + 48) / 96;
    // SAFETY: the window owns the region after a successful transfer only.
    unsafe {
        let region = CreateRoundRectRgn(0, 0, p.width + 1, p.height + 1, diameter, diameter);
        if region.is_invalid() {
            return false;
        }
        if SetWindowRgn(hwnd, Some(region), false) == 0 {
            let _ = DeleteObject(region.into());
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clamped_to_monitor_including_negative_coordinates_and_top_taskbar() {
        let work = RECT {
            left: -1920,
            top: 48,
            right: 0,
            bottom: 1080,
        };
        let p = place(work, POINT { x: -1910, y: 30 }, 144);
        assert_eq!((p.x, p.y, p.width, p.height), (-1902, 66, 528, 603));
        let p = place(work, POINT { x: -10, y: 1102 }, 192);
        assert_eq!((p.x + p.width, p.y + p.height), (-24, 1056));
        let p = place(
            RECT {
                left: 0,
                top: 0,
                right: 640,
                bottom: 320,
            },
            POINT::default(),
            192,
        );
        assert!(p.width <= 640 && p.height <= 320 && p.x >= 0 && p.y >= 0);
    }
}
