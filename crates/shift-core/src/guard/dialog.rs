//! Native, short-lived feedback. Neither the tray nor the sampler waits on the user.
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
const RELEASE: i32 = 32;
const CLOSE: i32 = 2;
pub(super) fn show(view: Dashboard, address: isize, event: Incident) -> bool {
    let ask = event.stage == Stage::Pending;
    let id = event.at_ms;
    thread::Builder::new()
        .name("relief-dialog".into())
        .spawn(move || {
            let body = message(&event, ask);
            let choice = dialog(&body, ask, || {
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
            let _ = DeleteObject(self.1.into());
        }
    }
}

fn dialog(body: &str, ask: bool, current: impl Fn() -> bool) -> Option<i32> {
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
        let scale = GetDpiForSystem() as i32;
        let px = |v: i32| v * scale / 96;
        let width = px(510);
        let height = px(262);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.lpszClassName,
            w!("ShiftApp · Аварийный сброс"),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            (GetSystemMetrics(SM_CXSCREEN) - width) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - height) / 2,
            width,
            height,
            None,
            None,
            Some(instance),
            None,
        )
        .ok()?;
        let font = CreateFontW(
            -px(16),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let _owned = Owned(h, font);
        let control =
            |id: i32, label: &str, x: i32, y: i32, width: i32, height: i32| -> Option<()> {
                let (class, extra) = if id == 0 {
                    (w!("STATIC"), WINDOW_STYLE(0))
                } else {
                    (w!("BUTTON"), WS_TABSTOP)
                };
                let child = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class,
                    &HSTRING::from(label),
                    WS_VISIBLE | WS_CHILD | extra,
                    px(x),
                    px(y),
                    px(width),
                    px(height),
                    Some(h),
                    Some(HMENU(id as usize as *mut _)),
                    Some(instance),
                    None,
                )
                .ok()?;
                SendMessageW(
                    child,
                    WM_SETFONT,
                    Some(WPARAM(font.0 as usize)),
                    Some(LPARAM(0)),
                );
                Some(())
            };
        control(0, body, 18, 14, 462, 152)?;
        control(
            CLOSE,
            if ask {
                "Не сейчас"
            } else {
                "Закрыть"
            },
            18,
            174,
            110,
            34,
        )?;
        if !ask {
            control(RELEASE, "Снять лимит", 138, 174, 134, 34)?;
        }
        control(
            ACCEPT,
            if ask {
                "Снизить нагрузку"
            } else {
                "Диагностика"
            },
            282,
            174,
            198,
            34,
        )?;
        if SetTimer(Some(h), 1, 500, None) == 0 {
            return None;
        }
        #[cfg(not(test))]
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        #[cfg(test)]
        {
            // Test only the controls we just created, without showing the dialog
            // or sending physical input to any application.
            let button = GetDlgItem(Some(h), if ask { ACCEPT } else { RELEASE }).ok()?;
            SendMessageW(button, BM_CLICK, None, None);
        }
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
mod tests {
    use super::*;
    #[test]
    fn hidden_window_routes_confirmation_and_release_to_its_own_thread() {
        for (ask, expected) in [(true, ACCEPT), (false, RELEASE)] {
            let result = thread::spawn(move || dialog("ShiftApp", ask, || true))
                .join()
                .unwrap();
            assert_eq!(result, Some(expected));
        }
        assert_eq!(dialog("expired", true, || false), None);
    }
}
