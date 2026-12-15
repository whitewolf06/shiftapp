use crate::{
    session::State,
    targets::Candidate,
    tray::{self, Tray},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, WPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::HSTRING,
};

pub const WORK: usize = 101;
pub const GAME: usize = 102;
pub const TOGGLE: usize = 103;
pub const EXIT: usize = 104;
pub const DEMO: usize = 105;
pub const PICK: usize = 106;
struct Popup(HMENU);
impl Popup {
    fn new() -> Result<Self, String> {
        // SAFETY: the returned menu is owned by Popup and destroyed once on drop.
        unsafe { CreatePopupMenu().map(Self).map_err(|e| e.to_string()) }
    }
    fn add(&self, id: usize, label: &str, flags: MENU_ITEM_FLAGS) -> Result<(), String> {
        let title = HSTRING::from(label.replace('&', "&&"));
        // SAFETY: AppendMenuW copies this terminated string. No submenu handles are used.
        unsafe { AppendMenuW(self.0, flags, id, &title).map_err(|e| e.to_string()) }
    }
    fn blank(&self) -> Result<(), String> {
        self.add(0, "", MF_SEPARATOR)
    }
    fn show(&self, hwnd: HWND) -> Result<usize, String> {
        let mut pt = POINT::default();
        // SAFETY: hwnd and the popup belong to the calling UI thread.
        unsafe {
            GetCursorPos(&mut pt).map_err(|e| e.to_string())?;
            let _ = SetForegroundWindow(hwnd);
            let id = TrackPopupMenu(
                self.0,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                None,
                hwnd,
                None,
            )
            .0;
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            Ok(id as usize)
        }
    }
}
impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: Popup owns the handle and cannot be cloned.
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}

pub fn open(hwnd: HWND, state: &State, tray: &Tray) -> Result<usize, String> {
    build(state, |id| tray.key(id))?.show(hwnd)
}

fn build(state: &State, key: impl Fn(i32) -> &'static str) -> Result<Popup, String> {
    let menu = Popup::new()?;
    let title = match state.target {
        Some(pid) if state.demo => format!("Тестовый процесс · PID {pid}"),
        Some(pid) => format!("ShiftApp · PID {pid}"),
        None => "ShiftApp · процесс не выбран".into(),
    };
    menu.add(0, &title, MF_GRAYED)?;
    if let Some(error) = &state.error {
        menu.add(0, &error.chars().take(100).collect::<String>(), MF_GRAYED)?;
    }
    menu.blank()?;
    let enabled = if state.active { MF_GRAYED } else { MF_STRING };
    let has_target = if state.target.is_some() {
        MF_STRING
    } else {
        MF_GRAYED
    };
    let current = if state.active { MF_CHECKED } else { MF_STRING };
    let other = if state.active { MF_STRING } else { MF_CHECKED };
    menu.add(WORK, &format!("Работа\t{}", key(tray::WORK)), other)?;
    menu.add(
        GAME,
        &format!("Игра\t{}", key(tray::GAME)),
        current | has_target,
    )?;
    menu.add(
        TOGGLE,
        &format!("Сменить режим\t{}", key(tray::TOGGLE)),
        has_target,
    )?;
    menu.blank()?;
    menu.add(PICK, "Выбрать фоновый процесс…", enabled)?;
    menu.add(DEMO, "Запустить тестовый процесс", enabled)?;
    menu.blank()?;
    menu.add(
        EXIT,
        if state.active {
            "Вернуть приоритет и выйти"
        } else {
            "Выйти"
        },
        MF_STRING,
    )?;
    Ok(menu)
}

pub fn choose(hwnd: HWND, targets: &[Candidate]) -> Result<Option<usize>, String> {
    let menu = Popup::new()?;
    menu.add(
        0,
        if targets.is_empty() {
            "Подходящих процессов нет"
        } else {
            "Какому процессу снизить приоритет в игре?"
        },
        MF_GRAYED,
    )?;
    for (i, target) in targets.iter().enumerate() {
        let flags = if target.eligible {
            MF_STRING
        } else {
            MF_GRAYED
        };
        menu.add(i + 1, &crate::projects::process_line(target), flags)?;
    }
    menu.blank()?;
    menu.add(targets.len() + 1, "Отмена", MF_STRING)?;
    Ok(menu
        .show(hwnd)?
        .checked_sub(1)
        .filter(|&i| i < targets.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(menu: &Popup, id: usize, flag: MENU_ITEM_FLAGS) -> bool {
        // SAFETY: this thread owns the menu and queries it before drop.
        let value = unsafe { GetMenuState(menu.0, id as u32, MF_BYCOMMAND) };
        assert_ne!(value, u32::MAX);
        value & flag.0 != 0
    }

    #[test]
    fn native_menu_follows_selected_target_and_profile() {
        let mut state = State::default();
        let empty = build(&state, |_| "").unwrap();
        assert!(has(&empty, WORK, MF_CHECKED));
        assert!(has(&empty, GAME, MF_GRAYED));
        assert!(has(&empty, TOGGLE, MF_GRAYED));
        assert!(!has(&empty, DEMO, MF_GRAYED));
        state.target = Some(1234);
        let work = build(&state, |_| "").unwrap();
        assert!(!has(&work, GAME, MF_GRAYED));
        assert!(!has(&work, PICK, MF_GRAYED));
        state.active = true;
        let game = build(&state, |_| "").unwrap();
        assert!(has(&game, GAME, MF_CHECKED));
        assert!(!has(&game, WORK, MF_CHECKED));
        assert!(has(&game, PICK, MF_GRAYED));
        assert!(has(&game, DEMO, MF_GRAYED));
        assert!(!has(&game, EXIT, MF_GRAYED));
    }
}
