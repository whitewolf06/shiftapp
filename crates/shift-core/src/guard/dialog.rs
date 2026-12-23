//! Native, short-lived feedback. Neither the tray nor the sampler waits on the user.
mod basic;
mod card;
mod skin;
use super::{Stage, history::Incident};
use crate::{agent_hub::Dashboard, window};
use std::{
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{HiDpi::GetDpiForSystem, WindowsAndMessaging::*},
    },
    core::{HSTRING, w},
};

const ACCEPT: i32 = 31;
const DECLINE: i32 = 33;
const RELEASE: i32 = 32;
const CLOSE: i32 = 2;
pub(super) fn show(view: Dashboard, address: isize, event: Incident, light: bool) -> bool {
    let ask = event.stage == Stage::Pending;
    let id = event.at_ms;
    thread::Builder::new()
        .name("relief-dialog".into())
        .spawn(move || {
            let choice = dialog(&event, Some(light), || {
                view.active_incident()
                    .is_some_and(|(n, s)| n == id && (s == Stage::Pending) == ask)
            })
            .unwrap_or(CLOSE);
            if ask {
                if view.answer(id, choice == ACCEPT) {
                    window::notify(address, window::GUARD_SAVE);
                }
            } else if choice == ACCEPT {
                window::notify(address, window::SHOW_DIAGNOSTICS);
            } else if choice == RELEASE && view.release_load(id) {
                window::notify(address, window::GUARD_SAVE);
            }
        })
        .is_ok()
}

fn message(row: &Incident, ask: bool) -> String {
    let mut signs = Vec::new();
    let sample = row.sample;
    if let Some(cpu) = sample.cpu {
        signs.push(format!("CPU {cpu}%"));
    }
    if let Some(ram) = sample.free_mib {
        signs.push(format!("свободно {ram} МиБ"));
    }
    if let Some(disk) = sample.disk {
        signs.push(format!("диск C: {}%", disk.busy));
    }
    if let Some(ms) = sample.lag_ms {
        signs.push(format!("отклик {ms} мс"));
    }
    let action = if ask {
        "Снизить нагрузку от сборок и тестов под управлением ShiftApp? Программы останутся открыты. Без ответа лимит не включится.".into()
    } else if row.failed > 0 {
        format!(
            "Групп с ограничением CPU — {}. Ошибок — {}. Проверь журнал в разделе «ИИ-агенты».",
            row.limited, row.failed
        )
    } else if row.limited > 0 {
        format!(
            "CPU временно ограничен. Групп под защитой — {}. После восстановления снимем лимит. Посмотри, что происходило в «Диагностике».",
            row.limited
        )
    } else {
        "Управляемых сборок и тестов сейчас нет. Новые тяжёлые заявки агентов отложены. Для поиска причины открой диагностику.".into()
    };
    format!(
        "{}\r\n{}\r\n\r\n{}",
        row.cause.label(),
        signs.join("  ·  "),
        action
    )
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: quit affects this dialog's private message loop only.
    unsafe {
        if let Some(result) = skin::dispatch(h, msg, w, l) {
            return result;
        }
        match msg {
            WM_COMMAND => PostQuitMessage((w.0 & 0xffff) as i32),
            WM_CLOSE => PostQuitMessage(CLOSE),
            _ => return DefWindowProcW(h, msg, w, l),
        }
    }
    LRESULT(0)
}

struct Owned(HWND, HFONT);
impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: owned controls are destroyed before deleting the font they use.
        unsafe {
            let _ = DestroyWindow(self.0);
            if !self.1.is_invalid() {
                let _ = DeleteObject(self.1.into());
            }
            skin::clear();
        }
    }
}

fn dialog(row: &Incident, light: Option<bool>, current: impl Fn() -> bool) -> Option<i32> {
    let ask = row.stage == Stage::Pending;
    if !current() {
        return None;
    }
    let deadline = Instant::now() + Duration::from_secs(if ask { 30 } else { 14 });
    // SAFETY: all HWNDs are confined to this thread. The class is process-local,
    // controls copy strings on creation, the timer is destroyed with the window.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        let instance = HINSTANCE(GetModuleHandleW(None).ok()?.0);
        let class = WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(proc),
            lpszClassName: w!("ShiftApp.Relief"),
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
            ..Default::default()
        };
        // Subsequent dialogs reuse the class.
        RegisterClassW(&class);
        let body = message(row, ask);
        let window = light
            .filter(|_| !crate::popup::high_contrast())
            .and_then(|light| skin::create(instance, row, light, &body))
            .or_else(|| basic::create(instance, &body, ask))?;
        let h = window.0;
        if !current() {
            return None;
        }
        if SetTimer(Some(h), 1, 500, None) == 0 {
            return None;
        }
        #[cfg(not(test))]
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        #[cfg(test)]
        tests::ready(h, ask)?;
        let mut msg = MSG::default();
        loop {
            match GetMessageW(&mut msg, None, 0, 0).0 {
                -1 => return None,
                0 => {
                    return (Instant::now() < deadline && current()).then_some(msg.wParam.0 as i32);
                }
                _ => {}
            }
            if msg.message == WM_TIMER && (Instant::now() >= deadline || !current()) {
                return None;
            }
            if !IsDialogMessageW(h, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

#[cfg(test)]
mod tests;
