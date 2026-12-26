use crate::{icons::Icons, session::State};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::{
        Input::KeyboardAndMouse::*,
        Shell::*,
        WindowsAndMessaging::{WM_APP, WM_CONTEXTMENU, WM_LBUTTONUP, WM_RBUTTONUP},
    },
};
pub const CALLBACK: u32 = WM_APP + 1;
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
pub const TOGGLE: i32 = 1;
pub const WORK: i32 = 2;
pub const GAME: i32 = 3;
pub const MARK: i32 = 4;
pub const RELIEF: i32 = 5;
const KEYS: [(i32, VIRTUAL_KEY, &str); 4] = [
    (TOGGLE, VK_F10, "Ctrl+Alt+F10"),
    (WORK, VK_F9, "Ctrl+Alt+F9"),
    (GAME, VK_F11, "Ctrl+Alt+F11"),
    (MARK, VK_F8, "Ctrl+Alt+F8"),
];

pub struct Tray {
    window: HWND,
    icons: Icons,
    pub installed: bool,
    pub keys: [bool; 4],
    relief: Option<bool>,
    test_shift: bool,
    modern: bool,
}
fn copy_text<const N: usize>(dest: &mut [u16; N], s: &str) {
    for (slot, unit) in dest.iter_mut().take(N - 1).zip(s.encode_utf16()) {
        *slot = unit;
    }
}

impl Tray {
    pub fn register(window: HWND, test_shift: bool) -> Result<Self, String> {
        let mut tray = Self {
            window,
            icons: Icons::new()?,
            installed: false,
            keys: [false; 4],
            relief: None,
            test_shift,
            modern: false,
        };
        let mut modifiers = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
        if test_shift {
            modifiers |= MOD_SHIFT;
        }
        for (i, (id, key, _)) in KEYS.iter().enumerate() {
            // SAFETY: window is owned by this thread and lives for the registration.
            tray.keys[i] =
                unsafe { RegisterHotKey(Some(window), *id, modifiers, key.0.into()).is_ok() };
        }
        tray.install()?;
        Ok(tray)
    }
    pub fn relief_key(&mut self, enabled: bool, test: bool) -> bool {
        // SAFETY: the tray owns this HWND and registration on the message thread.
        unsafe {
            if !enabled {
                if self.relief.take() == Some(true) {
                    let _ = UnregisterHotKey(Some(self.window), RELIEF);
                }
                return false;
            }
            *self.relief.get_or_insert_with(|| {
                let key = if test { VK_F7 } else { VK_DELETE };
                RegisterHotKey(
                    Some(self.window),
                    RELIEF,
                    MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
                    key.0.into(),
                )
                .is_ok()
            })
        }
    }
    pub fn relief_registered(&self) -> bool {
        self.relief == Some(true)
    }
    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            uCallbackMessage: CALLBACK,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            hIcon: self.icons.get(false),
            ..Default::default()
        }
    }
    pub fn install(&mut self) -> Result<(), String> {
        let mut data = self.data();
        copy_text(&mut data.szTip, "ShiftApp");
        // SAFETY: the structures and their icon handles are valid throughout both calls.
        unsafe {
            // TaskbarCreated may also be broadcast with an existing icon after a DPI change.
            self.installed = Shell_NotifyIconW(NIM_ADD, &data).as_bool()
                || Shell_NotifyIconW(NIM_MODIFY, &data).as_bool();
            if !self.installed {
                return Err("Не удалось добавить значок ShiftApp в трей.".into());
            }
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            self.modern = Shell_NotifyIconW(NIM_SETVERSION, &data).as_bool();
        }
        Ok(())
    }
    pub fn key(&self, id: i32) -> &'static str {
        let idx = (id - 1) as usize;
        if self.keys[idx] && self.test_shift {
            [
                "Ctrl+Alt+Shift+F10",
                "Ctrl+Alt+Shift+F9",
                "Ctrl+Alt+Shift+F11",
                "Ctrl+Alt+Shift+F8",
            ][idx]
        } else if self.keys[idx] {
            KEYS[idx].2
        } else {
            "сочетание недоступно"
        }
    }
    pub fn handles(&self, id: WPARAM) -> bool {
        KEYS.iter()
            .zip(self.keys)
            .any(|(&(n, _, _), registered)| registered && n as usize == id.0)
    }
    pub fn anchor(&self, param: WPARAM) -> WPARAM {
        // Legacy notifications supply an icon ID instead of screen coordinates.
        if self.modern { param } else { WPARAM(0) }
    }
    pub fn menu_event(&self, event: LPARAM) -> bool {
        let code = (event.0 & 0xffff) as u32;
        if self.modern {
            matches!(code, WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT)
        } else {
            matches!(code, WM_LBUTTONUP | WM_RBUTTONUP)
        }
    }
    pub fn warn(&self, text: &str) {
        self.balloon("ShiftApp · Перегрузка", text, NIIF_WARNING);
    }
    pub fn queue_result(&self, text: &str) {
        self.balloon("ShiftApp · Заявки", text, NIIF_INFO);
    }
    fn balloon(&self, title: &str, text: &str, flags: NOTIFY_ICON_INFOTIP_FLAGS) {
        let mut data = self.data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = flags;
        copy_text(&mut data.szInfoTitle, title);
        copy_text(&mut data.szInfo, text);
        // SAFETY: the owner and notification icon belong to this UI thread.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }

    pub fn update(&mut self, state: &State, pending: bool, notify: bool) {
        let mut data = self.data();
        data.hIcon = self.icons.get(state.active);
        let title = if pending {
            "Обработка…"
        } else if state.active {
            "Игра"
        } else {
            "Работа"
        };
        let target = &state.title;
        let caption = format!("ShiftApp · {title}\n{target}\n{}", self.key(TOGGLE));
        copy_text(&mut data.szTip, &caption);
        if notify && let Some(error) = &state.error {
            data.uFlags |= NIF_INFO;
            data.dwInfoFlags = NIIF_WARNING;
            copy_text(&mut data.szInfoTitle, "ShiftApp");
            copy_text(&mut data.szInfo, error);
        } else if notify && let Some(pid) = state.completed {
            data.uFlags |= NIF_INFO;
            data.dwInfoFlags = NIIF_INFO;
            copy_text(&mut data.szInfoTitle, "ShiftApp");
            copy_text(&mut data.szInfo, &format!("Сервер с PID {pid} завершён."));
        }
        // SAFETY: the window and the icons are owned by the active tray.
        self.installed = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() };
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        self.relief_key(false, false);
        // SAFETY: release only resources acquired for this window.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            for ((id, _, _), ok) in KEYS.iter().zip(self.keys) {
                if ok {
                    let _ = UnregisterHotKey(Some(self.window), *id);
                }
            }
        }
    }
}
