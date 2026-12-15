//! The only path from a review item to an irreversible single-process operation.
mod termination;
#[cfg(test)]
pub(crate) mod tests;

use crate::{
    forgotten::{self, Finding},
    tcp,
};
use std::time::{Duration, Instant};
use windows::{
    Win32::{Foundation::HWND, UI::WindowsAndMessaging::*},
    core::{HSTRING, w},
};

const DIALOG_STYLE: MESSAGEBOX_STYLE =
    MESSAGEBOX_STYLE(MB_YESNOCANCEL.0 | MB_ICONWARNING.0 | MB_DEFBUTTON2.0);
const EXPIRY: Duration = Duration::from_secs(30);

/// Single-use and non-serializable. No config flag, hotkey or command ID can mint one.
#[derive(Debug)]
pub struct Approval {
    server: Finding,
    at: Instant,
}

fn decision(server: Finding, answer: MESSAGEBOX_RESULT) -> Option<Approval> {
    if answer != IDYES || server.root.is_none() {
        return None;
    }
    Some(Approval {
        server,
        at: Instant::now(),
    })
}

pub fn ask(hwnd: HWND, server: Finding) -> Option<Approval> {
    let root = server.root.as_deref()?;
    let prompt = HSTRING::from(format!(
        "Принудительно завершить node.exe с PID {}?\n\nПроект — {}\nПапка — {}\nПорты — {}\n{}\n\nСервер перестанет отвечать. Несохранённые данные процесса могут потеряться. Вернуть его через режим «Работа» не получится.\n\nЗавершить только этот процесс?",
        server.pid,
        server.project,
        root.display(),
        server.port_text(),
        server.memory_text()
    ));
    // SAFETY: the owner is our tray window on this thread. The prompt remains
    // live until the modal dialog returns. No, Cancel, Escape and errors all deny.
    let answer = unsafe {
        MessageBoxW(
            Some(hwnd),
            &prompt,
            w!("ShiftApp · Подтверждение"),
            DIALOG_STYLE,
        )
    };
    decision(server, answer)
}

fn unchanged(previous: &Finding, now: &Finding) -> bool {
    previous.pid == now.pid
        && previous.creation == now.creation
        && previous.root.is_some()
        && previous.root == now.root
        && previous.parent_pid == now.parent_pid
        && previous.ports == now.ports
        && previous.orphan == now.orphan
        && previous.agent_worktree == now.agent_worktree
        && previous.large_private == now.large_private
}

fn verify(
    server: &Finding,
    at: Instant,
    scan: impl FnOnce() -> Result<Vec<Finding>, String>,
) -> Result<(), String> {
    let expired = "Подтверждение устарело. Повтори поиск и проверь процесс.";
    if at.elapsed() > EXPIRY {
        return Err(expired.into());
    }
    if !scan()?.iter().any(|current| unchanged(server, current)) {
        return Err("Изменился проект, порт или активность сервера. Повтори поиск.".into());
    }
    // An extra TCP read at the end also covers time spent resolving project roots.
    let network = tcp::snapshot()?;
    if !network
        .get(&server.pid)
        .is_some_and(|n| n.connections == 0 && n.ports == server.ports)
    {
        return Err("Состав портов или подключений изменился.".into());
    }
    if at.elapsed() > EXPIRY {
        return Err(expired.into());
    }
    Ok(())
}

impl Approval {
    pub fn finish(self) -> Result<(u32, u64), String> {
        let server = self.server;
        let key = (server.pid, server.creation);
        termination::finish(key.0, key.1, || verify(&server, self.at, forgotten::scan))?;
        Ok(key)
    }
}
