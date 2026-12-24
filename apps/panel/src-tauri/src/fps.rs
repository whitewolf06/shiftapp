//! The webview can request consent, never supply a command, path or argument.
use crate::Link;
use serde_json::{Value, json};
use windows::{
    Win32::{
        Foundation::HWND,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_HIDE},
    },
    core::{HSTRING, w},
};

pub fn request(link: Link, owner: isize) -> Result<Value, String> {
    let snapshot = link.call(json!({"kind":"status"}))?;
    let recording = &snapshot["diagnostics"];
    let key = recording["fps_permission"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|_| recording["recording"] == true)
        .ok_or("Проверь, что запись ещё идёт и сборщику нужны права.")?;
    let mut exe = std::env::current_exe().map_err(|_| "Не удалось определить папку ShiftApp.")?;
    exe.set_file_name("shift-fps.exe");
    if !exe.is_file() {
        return Err("В папке ShiftApp нет shift-fps.exe.".into());
    }
    // SAFETY: fixed sibling in this portable build. The only argument is a decimal
    // mapping identifier from the live core. The shell owns the consent UI.
    let result = unsafe {
        ShellExecuteW(
            Some(HWND(owner as _)),
            w!("runas"),
            &HSTRING::from(exe.as_os_str()),
            &HSTRING::from(key.to_string()),
            None,
            SW_HIDE,
        )
    };
    if result.0 as isize <= 32 {
        return Err("Сбор FPS не запущен. Диагностика продолжается.".into());
    }
    Ok(Value::Null)
}
