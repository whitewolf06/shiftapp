use crate::{
    session::State,
    tray::{self, Tray},
};
mod picker;
pub use picker::choose;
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
pub const CLEAR: usize = 107;
pub const REVIEW: usize = 108;
pub const THEME: usize = 109;
pub const DASHBOARD: usize = 110;
pub const PROJECTS: usize = 111;
pub const DIAGNOSTICS: usize = 112;
pub const RECORD: usize = 113;
pub const STOP_RECORD: usize = 114;
pub const DOCKER: usize = 115;
pub const RESUME: usize = 116;
pub const APPS: usize = 117;
const TIMER: usize = 120;
pub fn timer_action(id: usize) -> Option<shift_core::agents::AwakeAction> {
    use shift_core::agents::AwakeAction::*;
    Some(match id.checked_sub(TIMER)? {
        h @ (1 | 3 | 6) => Start {
            minutes: h as u32 * 60,
        },
        h @ (11 | 13 | 16) => Extend {
            minutes: (h as u32 - 10) * 60,
        },
        20 => Indefinite {},
        21 => Stop {},
        _ => return None,
    })
}

fn timer_menu(state: &State, menu: &Popup) -> Result<(), String> {
    let child = Popup::new()?;
    let status = state.agents.awake();
    let extend = status.remaining_seconds.is_some();
    let verb = if extend {
        "Продлить на"
    } else {
        "Включить на"
    };
    for (h, time) in [(1, "1 час"), (3, "3 часа"), (6, "6 часов")] {
        child.add(
            TIMER + h + if extend { 10 } else { 0 },
            &format!("{verb} {time}"),
            MF_STRING,
        )?;
    }
    child.add(
        TIMER + 20,
        "До отмены",
        if status.active && !extend {
            MF_CHECKED
        } else {
            MF_STRING
        },
    )?;
    child.add(
        TIMER + 21,
        "Выключить",
        if status.active { MF_STRING } else { MF_GRAYED },
    )?;
    menu.submenu(
        child,
        &format!("Не засыпать\t{}", status.countdown()),
        MF_STRING,
    )
}
struct Popup(HMENU);
impl Popup {
    fn new() -> Result<Self, String> {
        // SAFETY: the returned menu is owned by Popup and destroyed once on drop.
        unsafe { CreatePopupMenu().map(Self).map_err(|e| e.to_string()) }
    }
    fn add(&self, id: usize, label: &str, flags: MENU_ITEM_FLAGS) -> Result<(), String> {
        let title = HSTRING::from(label.replace('&', "&&"));
        // SAFETY: AppendMenuW copies the terminated string. For MF_POPUP the
        // caller holds the child menu until ownership transfers on success.
        unsafe { AppendMenuW(self.0, flags, id, &title).map_err(|e| e.to_string()) }
    }
    fn blank(&self) -> Result<(), String> {
        self.add(0, "", MF_SEPARATOR)
    }
    fn submenu(&self, child: Popup, label: &str, flags: MENU_ITEM_FLAGS) -> Result<(), String> {
        self.add(child.0.0 as usize, label, MF_POPUP | flags)?;
        // The parent now owns and destroys the child menu on drop.
        std::mem::forget(child);
        Ok(())
    }
    fn show(&self, hwnd: HWND) -> Result<usize, String> {
        self.show_at(hwnd, Self::cursor()?)
    }
    fn cursor() -> Result<POINT, String> {
        let mut pt = POINT::default();
        // SAFETY: the output structure lives for the duration of the call.
        unsafe {
            GetCursorPos(&mut pt).map_err(|e| e.to_string())?;
        }
        Ok(pt)
    }
    fn show_at(&self, hwnd: HWND, pt: POINT) -> Result<usize, String> {
        // SAFETY: hwnd and the popup belong to the calling UI thread.
        unsafe {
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

pub fn open(
    hwnd: HWND,
    state: &State,
    tray: &Tray,
    light: Option<bool>,
    recording: bool,
) -> Result<usize, String> {
    build(state, |id| tray.key(id), light, recording)?.show(hwnd)
}

fn build(
    state: &State,
    key: impl Fn(i32) -> &'static str,
    light: Option<bool>,
    recording: bool,
) -> Result<Popup, String> {
    let menu = Popup::new()?;
    menu.add(0, &state.title, MF_GRAYED)?;
    if let Some(pid) = state.completed {
        menu.add(0, &format!("Сервер с PID {pid} завершён"), MF_GRAYED)?;
    }
    if state.active {
        menu.add(
            0,
            &format!(
                "К восстановлению · {}",
                state.pending_count + state.docker.pending + state.apps.pending
            ),
            MF_GRAYED,
        )?;
    }
    if let Some(error) = &state.error {
        menu.add(0, &error.chars().take(100).collect::<String>(), MF_GRAYED)?;
    }
    menu.blank()?;
    let enabled = if state.active { MF_GRAYED } else { MF_STRING };
    let has_target = if state.active || state.has_targets() {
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
    if state.automation.held && !state.active {
        menu.add(RESUME, "Вернуть автоматическое переключение", MF_STRING)?;
    }
    menu.add(DASHBOARD, "Открыть ShiftApp", MF_STRING)?;
    menu.add(PROJECTS, "Игровая группа…", MF_STRING)?;
    menu.add(DOCKER, "Контейнеры Docker…", MF_STRING)?;
    menu.add(PICK, "Системный список проектов…", MF_STRING)?;
    menu.add(REVIEW, "Проверить забытые серверы…", MF_STRING)?;
    timer_menu(state, &menu)?;
    menu.add(DIAGNOSTICS, "Диагностика…", MF_STRING)?;
    if recording {
        menu.add(STOP_RECORD, "Остановить запись диагностики", MF_STRING)?;
    } else {
        menu.add(RECORD, "Начать запись диагностики", MF_STRING)?;
    }
    if state.target.is_some() {
        menu.add(CLEAR, "Сбросить выбор процессов", enabled)?;
    }
    menu.add(DEMO, "Запустить тестовый процесс", enabled)?;
    menu.blank()?;
    if let Some(light) = light {
        menu.add(
            THEME,
            "Светлая тема",
            if light { MF_CHECKED } else { MF_STRING },
        )?;
    }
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
        let empty = build(&state, |_| "", None, false).unwrap();
        assert!(!has(&empty, RECORD, MF_GRAYED));
        assert!(has(&empty, WORK, MF_CHECKED));
        assert!(has(&empty, GAME, MF_GRAYED));
        assert!(has(&empty, TOGGLE, MF_GRAYED));
        assert!(!has(&empty, DEMO, MF_GRAYED));
        state.target = Some(1234);
        let work = build(&state, |_| "", Some(false), false).unwrap();
        assert!(!has(&work, THEME, MF_CHECKED));
        assert!(!has(&work, GAME, MF_GRAYED));
        assert!(!has(&work, PICK, MF_GRAYED));
        state.active = true;
        let game = build(&state, |_| "", Some(true), true).unwrap();
        assert!(!has(&game, STOP_RECORD, MF_GRAYED));
        assert!(has(&game, THEME, MF_CHECKED));
        assert!(has(&game, GAME, MF_CHECKED));
        assert!(!has(&game, WORK, MF_CHECKED));
        assert!(!has(&game, PICK, MF_GRAYED));
        assert!(has(&game, DEMO, MF_GRAYED));
        assert!(has(&game, CLEAR, MF_GRAYED));
        assert!(!has(&game, EXIT, MF_GRAYED));
    }
}
