//! Native buttons retain their names, tab order and click handling. Only their
//! paint is customized. Each short-lived dialog owns one thread and one image.
use super::{ACCEPT, CLOSE, Incident, Owned, RELEASE, REPORT_LAG};
use crate::popup::{
    layout,
    relief::{self, Artwork, px},
};
use std::cell::{Cell, RefCell};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{
            Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED},
            Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, w},
};

thread_local! {
    static IMAGE: RefCell<Option<Artwork>>=const { RefCell::new(None) };
    static HOT: Cell<usize>=const {Cell::new(0)};
}
pub(super) fn clear() {
    IMAGE.take();
    HOT.set(0);
}

pub(super) fn create(
    instance: HINSTANCE,
    row: &Incident,
    light: bool,
    body: &str,
) -> Option<Owned> {
    let card = super::card::describe(row, light);
    let p = layout::centered(relief::SIZE)?;
    let image = Artwork::prepare(&card, p.dpi)?;
    // SAFETY: all windows belong to the dialog thread. Controls copy the
    // labels. The parent owns all child windows even on an early return.
    unsafe {
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("ShiftApp.Relief"),
            &HSTRING::from(format!("ShiftApp · Аварийный сброс · {body}")),
            WS_POPUP | WS_CLIPCHILDREN,
            p.x,
            p.y,
            p.width,
            p.height,
            None,
            None,
            Some(instance),
            None,
        )
        .ok()?;
        let owner = Owned(h, HFONT::default());
        if !layout::shape(h, &p) {
            return None;
        }
        let scale = |n| px(p.dpi, n);
        let [secondary, primary] = relief::buttons(card.feedback);
        let buttons = [
            (
                CLOSE,
                if row.cause == super::Cause::Manual && !card.feedback {
                    "Отменить сброс"
                } else {
                    "Закрыть"
                },
                relief::CLOSE,
            ),
            (
                if row.stage == super::Stage::Pending {
                    super::DECLINE
                } else {
                    RELEASE
                },
                card.secondary,
                secondary,
            ),
            (REPORT_LAG, relief::FEEDBACK_LABEL, relief::FEEDBACK),
            (ACCEPT, card.primary, primary),
        ];
        for (id, label, [x, y, w, hgt]) in buttons {
            if id == REPORT_LAG && !card.feedback {
                continue;
            }
            let button = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("BUTTON"),
                &HSTRING::from(label),
                WS_TABSTOP | WS_CHILD | WS_VISIBLE | WINDOW_STYLE(BS_OWNERDRAW as u32),
                scale(x),
                scale(y),
                scale(x + w) - scale(x),
                scale(y + hgt) - scale(y),
                Some(h),
                Some(HMENU(id as usize as *mut _)),
                Some(instance),
                None,
            )
            .ok()?;
            let _ = SetWindowSubclass(button, Some(hover), id as usize, 0);
        }
        IMAGE.set(Some(image));
        Some(owner)
    }
}

unsafe extern "system" fn hover(
    h: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    const LEAVE: u32 = 0x02a3;
    // SAFETY: registered only on this thread's standard buttons. Never retain
    // a borrowed image while forwarding messages to the control.
    unsafe {
        if msg == WM_MOUSEMOVE && HOT.replace(id) != id {
            let mut event = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                ..Default::default()
            };
            let _ = TrackMouseEvent(&mut event);
            let _ = InvalidateRect(Some(h), None, false);
        } else if msg == LEAVE {
            if HOT.get() == id {
                HOT.set(0);
            }
            let _ = InvalidateRect(Some(h), None, false);
        }
        DefSubclassProc(h, msg, w, l)
    }
}

fn draw(dc: HDC, rect: [i32; 4], state: i32) -> bool {
    IMAGE.with_borrow(|img| {
        img.as_ref()
            .is_some_and(|frame| frame.copy(dc, rect, state))
    })
}

pub(super) unsafe fn dispatch(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if !IMAGE.with_borrow(Option::is_some) {
        return None;
    }
    // SAFETY: invoked only from the window proc. WM_DRAWITEM supplies a
    // synchronous DRAWITEMSTRUCT with a live DC for our own buttons.
    unsafe {
        match msg {
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut paint);
                draw(dc, [0, 0, relief::SIZE[0], relief::SIZE[1]], 0);
                let _ = EndPaint(h, &paint);
            }
            WM_PRINTCLIENT => {
                draw(
                    HDC(w.0 as *mut _),
                    [0, 0, relief::SIZE[0], relief::SIZE[1]],
                    0,
                );
            }
            WM_DRAWITEM if l.0 != 0 => {
                let feedback =
                    IMAGE.with_borrow(|img| img.as_ref().is_some_and(|art| art.feedback));
                let [secondary, primary] = relief::buttons(feedback);
                let rect = match w.0 as i32 {
                    CLOSE => relief::CLOSE,
                    ACCEPT => primary,
                    RELEASE | super::DECLINE => secondary,
                    REPORT_LAG if feedback => relief::FEEDBACK,
                    _ => return None,
                };
                let item = &*(l.0 as *const DRAWITEMSTRUCT);
                let state = if item.itemState.0 & ODS_SELECTED.0 != 0 {
                    2
                } else if HOT.get() == w.0 {
                    1
                } else {
                    0
                };
                draw(item.hDC, rect, state);
                if item.itemState.0 & ODS_FOCUS.0 != 0 {
                    let mut r = item.rcItem;
                    r.left += 5;
                    r.top += 5;
                    r.right -= 5;
                    r.bottom -= 5;
                    let _ = DrawFocusRect(item.hDC, &r);
                }
                return Some(LRESULT(1));
            }
            _ => return None,
        }
    }
    Some(LRESULT(0))
}
