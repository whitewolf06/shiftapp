//! One modeless native popup on the notification thread. The main loop continues
//! dispatching hotkeys and profile replies even while the panel is visible.
mod events;
pub(crate) mod layout;
mod meters;
mod paint;
mod theme;
pub(crate) mod timer;
mod view;

use crate::{session::State, window};
pub(crate) use meters::Meters;
pub(crate) use paint::relief;
use std::cell::RefCell;
pub(crate) use theme::high_contrast;
pub(crate) use view::Item;
use view::View;
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, WPARAM},
        Graphics::Gdi::{InvalidateRect, UpdateWindow},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

const WIDTH: i32 = 352;
const HEIGHT: i32 = 442;
const TIMER: usize = 1;

struct Surface {
    dashboard: crate::agent_hub::Dashboard,
    owner: HWND,
    test: bool,
    visible: bool,
    painted: bool,
    view: View,
    meters: Meters,
    pressed: Option<Item>,
    request: Option<Item>,
}

// The instance lock allows one core per UI thread. Keep Rust pointers out of
// messages. Release every RefCell borrow before a Win32 call that can dispatch.
thread_local! {static SURFACE:RefCell<Option<Surface>>=const {RefCell::new(None)};}
fn with_surface<T>(f: impl FnOnce(&mut Surface) -> T) -> Option<T> {
    SURFACE.with_borrow_mut(|slot| slot.as_mut().map(f))
}

pub struct Popup {
    pub hwnd: HWND,
    owner: HWND,
    test: bool,
    fonts: Option<theme::Fonts>,
    theme: theme::Theme,
}

impl Popup {
    pub fn create(owner: HWND, config: &crate::Config) -> Option<Self> {
        // SAFETY: this module and class live until exit. The window and its
        // hidden owner belong to the same thread. No application pointers cross FFI.
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None).ok()?.0);
            let class = WNDCLASSW {
                hInstance: instance,
                lpszClassName: w!("ShiftApp.Tray"),
                hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
                lpfnWndProc: Some(events::procedure),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return None;
            }
            let test = config.test;
            let style = WS_EX_TOOLWINDOW
                | if test {
                    WS_EX_NOACTIVATE
                } else {
                    WS_EX_TOPMOST
                };
            let hwnd = CreateWindowExW(
                style,
                class.lpszClassName,
                w!("ShiftApp"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                Some(owner),
                None,
                Some(instance),
                None,
            )
            .ok()?;
            Some(Self {
                hwnd,
                owner,
                test,
                fonts: None,
                theme: theme::Theme::load(&config.dir),
            })
        }
    }

    pub fn light(&self) -> bool {
        self.theme.light
    }

    pub fn switch_theme(&mut self) -> Result<(), String> {
        self.theme.switch()?;
        if with_surface(|s| {
            s.view.light = self.theme.light;
            s.visible
        }) == Some(true)
        {
            events::redraw(self.hwnd);
        }
        Ok(())
    }

    pub fn toggle(&mut self, state: &State, pos: WPARAM) -> bool {
        if with_surface(|s| s.visible).unwrap_or(false) {
            self.close();
            return true;
        }
        if !self.test && theme::high_contrast() {
            return false;
        }
        let Some(p) = layout::locate(self.owner, pos) else {
            return false;
        };
        self.fonts.get_or_insert_with(theme::Fonts::load);
        let mut meters = Meters::default();
        let (cpu, ram) = meters.sample();
        let mut view = View {
            dpi: p.dpi,
            light: self.theme.light,
            cpu,
            ram,
            ..Default::default()
        };
        view.sync(state, false);
        let owner = self.owner;
        let hwnd = self.hwnd;
        SURFACE.set(Some(Surface {
            dashboard: state.agents.clone(),
            owner,
            test: self.test,
            visible: false,
            painted: false,
            view,
            meters,
            pressed: None,
            request: None,
        }));
        let z = if self.test { HWND_BOTTOM } else { HWND_TOPMOST };
        // SAFETY: move the hidden popup first, so DPI notifications during the
        // move cannot dismiss a just-opened panel. No activation in test sessions.
        unsafe {
            if SetWindowPos(hwnd, Some(z), p.x, p.y, p.width, p.height, SWP_NOACTIVATE).is_err()
                || !layout::shape(hwnd, &p)
            {
                return false;
            }
            with_surface(|s| s.visible = true);
            if SetWindowPos(
                hwnd,
                Some(z),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            )
            .is_err()
            {
                self.close();
                return false;
            }
            if !self.test && !SetForegroundWindow(hwnd).as_bool() {
                self.close();
                return false;
            }
            if with_surface(|s| s.visible && !s.painted) == Some(true) {
                let _ = InvalidateRect(Some(hwnd), None, false);
                let _ = UpdateWindow(hwnd);
            }
            if with_surface(|s| s.visible && s.painted) != Some(true)
                || SetTimer(Some(hwnd), TIMER, 500, None) == 0
            {
                self.close();
                return false;
            }
        }
        true
    }

    pub fn refresh(&self, state: &State, busy: bool) {
        if with_surface(|s| {
            if s.visible {
                s.view.sync(state, busy)
            }
            s.visible
        }) == Some(true)
        {
            events::redraw(self.hwnd);
        }
    }

    pub fn opening(&self) {
        if with_surface(|s| {
            s.view.opening = s.visible;
            s.visible
        }) == Some(true)
        {
            events::redraw(self.hwnd);
            // SAFETY: let the user see the pending state before CreateProcessW.
            unsafe {
                let _ = UpdateWindow(self.hwnd);
            }
        }
    }

    pub fn finish_opening(&self) {
        if with_surface(|s| s.view.opening) == Some(true) {
            self.close()
        }
    }

    pub fn take(&self) -> Option<Item> {
        with_surface(|s| s.request.take()).flatten()
    }

    pub fn close(&self) {
        events::hide(self.hwnd)
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        self.close();
        // SAFETY: the popup is torn down on its owner thread before unloading fonts.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
        SURFACE.set(None);
        paint::clear();
    }
}
