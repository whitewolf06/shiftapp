//! Native, short-lived feedback. Neither the tray nor the sampler waits on the user.
mod basic;
mod card;
mod skin;
use super::{Stage, history::Incident, pressure::Cause};
use crate::{agent_hub::Dashboard, window};
use std::{
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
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

impl crate::App {
    pub(crate) fn relieve(&mut self) {
        if !self.dialogs.show_prompt(
            self.state.agents.clone(),
            self.hwnd.0 as isize,
            self.popup.as_ref().is_some_and(|popup| popup.light()),
            !self.config.test,
        ) {
            self.tray.warn("Не удалось открыть окно ручного сброса.");
        }
    }
    fn show_relief(&mut self, row: Incident) -> bool {
        self.dialogs.show(
            self.state.agents.clone(),
            self.hwnd.0 as isize,
            row,
            self.popup.as_ref().is_some_and(|p| p.light()),
        )
    }
    pub(crate) fn pressure(&mut self) {
        let view = self.state.agents.clone();
        let Some(text) = view.notice() else { return };
        let Some(row) = view.guard_events().pop_front() else {
            return;
        };
        if row.stage != Stage::Watch && self.diagnostics.status().recording {
            let _ = self.diagnostics.mark();
        }
        if self.config.test {
            return;
        }
        let ask = row.stage == Stage::Pending;
        let id = row.at_ms;
        if row.stage != Stage::Watch && !self.show_relief(row) {
            if ask && view.answer(id, false) {
                self.monitor.changed();
            }
            self.tray.warn(&text);
        }
    }
}

const ACCEPT: i32 = 31;
const DECLINE: i32 = 33;
const RELEASE: i32 = 32;
const CLOSE: i32 = 2;
const REPORT_LAG: i32 = 34;

fn is_manual_prompt(row: &Incident) -> bool {
    row.cause == Cause::Manual && row.stage == Stage::Pending
}

#[derive(Default)]
pub(crate) struct Dialogs {
    manual: Option<(u64, Weak<AtomicBool>)>,
    prompt: Weak<AtomicBool>,
}

impl Dialogs {
    // Only the live window owns the strong reference. Once it hides, the next
    // hotkey opens a fresh view of the same incident, never a second incident.
    fn presentation(&mut self, event: &Incident) -> Option<Arc<AtomicBool>> {
        let signal = Arc::new(AtomicBool::new(false));
        if event.cause == Cause::Manual {
            if let Some((id, previous)) = &self.manual
                && *id == event.at_ms
                && let Some(refresh) = previous.upgrade()
            {
                refresh.store(true, Ordering::Release);
                return None;
            }
            self.manual = Some((event.at_ms, Arc::downgrade(&signal)));
        }
        Some(signal)
    }

    fn show_prompt(&mut self, view: Dashboard, address: isize, light: bool, visible: bool) -> bool {
        if let Some(refresh) = self.prompt.upgrade() {
            refresh.store(true, Ordering::Release);
            return true;
        }
        let refresh = Arc::new(AtomicBool::new(false));
        self.prompt = Arc::downgrade(&refresh);
        let event = view.manual_prompt();
        thread::Builder::new()
            .name("relief-prompt".into())
            .spawn(move || {
                let choice = display(&event, Some(light), &refresh, visible, || true);
                apply_prompt(&view, address, event, choice);
            })
            .is_ok()
    }

    fn show(&mut self, view: Dashboard, address: isize, event: Incident, light: bool) -> bool {
        let Some(refresh) = self.presentation(&event) else {
            return true;
        };
        let ask = event.stage == Stage::Pending;
        let id = event.at_ms;
        thread::Builder::new()
            .name("relief-dialog".into())
            .spawn(move || {
                let choice = display(&event, Some(light), &refresh, true, || {
                    view.active_incident()
                        .is_some_and(|(n, s)| n == id && (s == Stage::Pending) == ask)
                });
                if !ask && choice == Some(ACCEPT) {
                    window::notify(address, window::SHOW_DIAGNOSTICS);
                } else if apply_choice(&view, &event, choice) {
                    window::notify(address, window::GUARD_SAVE);
                }
            })
            .is_ok()
    }
}

fn apply_prompt(view: &Dashboard, address: isize, event: Incident, choice: Option<i32>) {
    match choice {
        Some(ACCEPT) => {
            view.reset_load();
            window::notify(address, window::GUARD_SAVE);
        }
        Some(REPORT_LAG) => {
            let id = view.report_lag(event);
            window::notify_value(
                address,
                window::WORK_LAG,
                id as u32 as usize,
                (id >> 32) as isize,
            );
        }
        _ => {}
    }
}

fn apply_choice(view: &Dashboard, event: &Incident, choice: Option<i32>) -> bool {
    if event.stage == Stage::Pending {
        return view.answer(event.at_ms, choice == Some(ACCEPT));
    }
    // A timeout or a rendering failure is not an explicit cancellation.
    let cancel = choice == Some(RELEASE) || (event.cause == Cause::Manual && choice == Some(CLOSE));
    cancel && view.release_load(event.at_ms)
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
    let action = if is_manual_prompt(row) {
        "Отметь подлагивание или временно снизь нагрузку. Сброс ограничит задачи, запущенные через ShiftApp.".into()
    } else if ask {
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

#[cfg(test)]
fn dialog(row: &Incident, light: Option<bool>, current: impl Fn() -> bool) -> Option<i32> {
    display(row, light, &AtomicBool::new(false), false, current)
}

fn display(
    row: &Incident,
    light: Option<bool>,
    refresh: &AtomicBool,
    visible: bool,
    current: impl Fn() -> bool,
) -> Option<i32> {
    let ask = row.stage == Stage::Pending;
    if !current() {
        return None;
    }
    let ttl = Duration::from_secs(if ask { 30 } else { 14 });
    let mut deadline = Instant::now() + ttl;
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
            .or_else(|| {
                basic::create(
                    instance,
                    &body,
                    ask,
                    row.cause == Cause::Manual,
                    is_manual_prompt(row),
                )
            })?;
        let h = window.0;
        if !current() {
            return None;
        }
        if SetTimer(Some(h), 1, 500, None) == 0 {
            return None;
        }
        if visible && !cfg!(test) {
            if is_manual_prompt(row) {
                let _ = ShowWindow(h, SW_SHOW);
                let _ = SetForegroundWindow(h);
            } else {
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            }
        }
        #[cfg(test)]
        tests::ready(h, ask)?;
        let mut msg = MSG::default();
        loop {
            match GetMessageW(&mut msg, None, 0, 0).0 {
                -1 => return None,
                0 => {
                    return current().then_some(msg.wParam.0 as i32);
                }
                _ => {}
            }
            if msg.message == WM_TIMER {
                if !current() {
                    return None;
                }
                if refresh.swap(false, Ordering::AcqRel) {
                    deadline = Instant::now() + ttl;
                    if visible && !cfg!(test) {
                        let _ = ShowWindow(h, SW_RESTORE);
                        let _ = SetForegroundWindow(h);
                    }
                } else if Instant::now() >= deadline {
                    return None;
                }
            }
            if msg.message == WM_KEYDOWN
                && msg.wParam.0 == windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE.0 as usize
            {
                return current().then_some(CLOSE);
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
