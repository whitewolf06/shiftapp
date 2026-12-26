//! On-demand companion. Only the core can change the profile or selection.
mod bridge;
mod docker;
mod inventory;
mod servers;

use crate::{App, Config, menu, popup::Meters, session::Action, worker::Command};
use bridge::{Answer, Message, Request};
use serde_json::Value;
use std::{
    process::{Child, Command as Process, Stdio},
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM},
    UI::WindowsAndMessaging::*,
};

struct Connection {
    child: Child,
    inbox: Receiver<Message>,
    page: &'static str,
    navigation: u64,
    ready: bool,
    meters: Meters,
    reply: Option<Answer>,
    servers: servers::Catalog,
}

#[derive(Default)]
pub(crate) struct Panel {
    generation: u64,
    pub(crate) revision: u64,
    slot: u8,
    disconnected: Option<Instant>,
    connection: Option<Connection>,
}

impl Panel {
    pub fn loading(&self) -> bool {
        self.connection.as_ref().is_some_and(|conn| !conn.ready)
    }
    pub fn open(&mut self, config: &Config, owner: HWND, page: &'static str) -> Result<(), String> {
        if let Some(conn) = &mut self.connection
            && matches!(conn.child.try_wait(), Ok(None))
        {
            conn.page = page;
            conn.navigation += 1;
            // A previous panel may still be flushing its profile after its
            // window has closed. Do not lose a rapid reopen in that interval.
            if !conn.ready || config.test || focus(conn.child.id()) {
                return Ok(());
            }
        }
        let reopening = self.connection.take().is_some()
            || self
                .disconnected
                .take()
                .is_some_and(|t| t.elapsed() < Duration::from_secs(10));
        self.slot = if reopening { (self.slot + 1) % 4 } else { 0 };
        self.generation += 1;
        let path = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("shift-ui.exe");
        let mut cmd = Process::new(path);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("SHIFTAPP_PANEL_DIR", &config.dir)
            .env("SHIFTAPP_PANEL_SLOT", self.slot.to_string())
            // The panel uses only packaged content and small two-dimensional charts.
            // This setting is scoped to its embedded runtime, never the user's browser.
            .env("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS","--disable-gpu --disable-background-networking --no-first-run --disable-sync --disable-extensions")
            .env_remove("SHIFTAPP_PANEL_TEST")
            .env_remove("WEBVIEW2_USER_DATA_FOLDER");
        if config.test {
            cmd.env("SHIFTAPP_PANEL_TEST", self.generation.to_string());
            let log = std::fs::File::create(
                config
                    .dir
                    .join(format!("panel-stderr-{}.txt", self.generation)),
            )
            .map_err(|e| e.to_string())?;
            cmd.stderr(log);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Проверь, что shift-ui.exe лежит рядом с ShiftApp. {e}"))?;
        if config.test {
            let _ = std::fs::write(
                config
                    .dir
                    .join(format!("panel-start-{}.txt", self.generation)),
                child.id().to_string(),
            );
        }
        let inbox = bridge::start(
            child.stdout.take().unwrap(),
            child.stdin.take().unwrap(),
            owner.0 as isize,
        )
        .map_err(|e| format!("Не удалось связаться с панелью. {e}"))?;
        self.connection = Some(Connection {
            child,
            inbox,
            page,
            navigation: 1,
            ready: false,
            meters: Meters::default(),
            reply: None,
            servers: servers::Catalog::default(),
        });
        Ok(())
    }
}

fn focus(pid: u32) -> bool {
    unsafe extern "system" fn visit(hwnd: HWND, id: LPARAM) -> windows::core::BOOL {
        // SAFETY: the handle is from this enumeration. Only show our child's own top-level window.
        unsafe {
            let mut owner = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut owner));
            if owner == id.0 as u32
                && IsWindowVisible(hwnd).as_bool()
                && GetWindow(hwnd, GW_OWNER).is_err()
            {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindowAsync(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
                return false.into();
            }
            true.into()
        }
    }
    // SAFETY: pass only a PID, never a pointer. No data outlives enumeration.
    unsafe { EnumWindows(Some(visit), LPARAM(pid as isize)).is_err() }
}

impl App {
    fn ui_disconnected(&mut self) {
        let starting = self.panel.loading();
        self.panel.connection = None;
        self.panel.disconnected = Some(Instant::now());
        if starting && !self.exiting {
            if let Some(p) = &self.popup {
                p.finish_opening();
            }
            if !self.config.test {
                crate::window::error(
                    "Не удалось открыть панель ShiftApp. Проверь WebView2. Список проектов доступен в меню «…».",
                );
            }
        }
    }
    pub fn ui_request(&mut self) {
        let Some(connection) = self.panel.connection.as_mut() else {
            return;
        };
        let blocked = self.config.test || self.state.active || self.exiting || self.pending > 0;
        if let Some((approval, answer)) = connection.servers.answered() {
            match approval {
                None => answer.send(Ok(Value::Null)),
                Some(_) if blocked => {
                    answer.send(Err("Режим изменился. Повтори проверку в «Работе».".into()))
                }
                Some(approved) => self.ui_apply(Action::Finish(approved), answer),
            }
            return;
        }
        let Message {
            request,
            containers,
            selection,
            answer,
            sent,
        } = match connection.inbox.try_recv() {
            Ok(message) => message,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return self.ui_disconnected(),
        };
        if self.exiting || sent.elapsed() > Duration::from_secs(10) {
            answer.send(Err("Команда устарела. Проверь режим в трее.".into()));
            return;
        }
        if matches!(request, Request::Relieve) {
            self.relieve();
            answer.send(Ok(self.ui_state()));
            return;
        }
        if let Request::CancelPriority { ref id } = request {
            if self.state.agents.cancel_priority(id) {
                answer.send(Ok(self.ui_state()));
            } else {
                answer.send(Err("Заявка уже запущена или завершена.".into()));
            }
            return;
        }
        if let Request::ReleaseLoad { at_ms } = request {
            if self.state.agents.release_load(at_ms) {
                self.monitor.changed();
                answer.send(Ok(self.ui_state()));
            } else {
                answer.send(Err("Эпизод уже завершён.".to_owned()));
            }
            return;
        }
        if let Request::Trace { at_ms } = request {
            answer.send(self.state.agents.trace(at_ms));
            return;
        }
        if matches!(request, Request::AppList) {
            let scope = crate::targets::apps::Scope::new(&self.config.dir, self.config.test);
            let saved = self.state.apps.rules.clone();
            std::thread::spawn(move || {
                answer.send(scope.catalog(&saved).map(|rows| serde_json::json!(rows)))
            });
            return;
        }
        if matches!(request, Request::Outside) {
            if !self.state.active || self.pending > 0 || self.diagnostics.status().recording {
                answer.send(Err("Режим изменился. Проверь состояние записи.".into()));
            } else {
                crate::diagnostics::preview(&self.state, self.config.test, move |data| {
                    answer.send(data)
                });
            }
            return;
        }
        if let Request::Recent { session, after } = request {
            self.diagnostics
                .recent(session, after, move |data| answer.send(data));
            return;
        }
        if let Request::History { file, at, wide } = request {
            self.diagnostics
                .history(file, at, wide, move |data| answer.send(data));
            return;
        }
        if matches!(request, Request::Servers) {
            connection.servers.load(answer, self.config.test);
            return;
        }
        if let Request::ConfirmServer {
            scan,
            pid,
            creation,
        } = request
        {
            if blocked {
                answer.send(Err("Завершение доступно только в режиме «Работа».".into()));
            } else {
                connection
                    .servers
                    .ask(scan, pid, &creation, self.hwnd.0 as isize, answer);
            }
            return;
        }
        if let Request::Pulse { revision, details } = request {
            answer.send(Ok(self.panel_status(Some((revision, details)))));
            return;
        }
        if matches!(request, Request::Status) {
            if self.panel.loading() {
                self.panel.connection.as_mut().unwrap().ready = true;
                if let Some(p) = &self.popup {
                    p.finish_opening();
                }
            }
            answer.send(Ok(self.ui_state()));
            return;
        }
        if self.pending != 0 {
            answer.send(Err("Дождись завершения предыдущей команды.".into()));
            return;
        }
        let action = match request {
            Request::WorkCpu { target } => Action::WorkCpu(target),
            Request::Agents { settings } => Action::Agents(settings),
            Request::Protection { settings } => Action::Protection(settings),
            Request::Applications { rules } => Action::Applications(rules),
            Request::Policy { scope, rule } => Action::Policy(scope, rule),
            Request::Configure { rules } => Action::Configure(rules),
            Request::Startup { on } => Action::Startup(on),
            Request::Resume => Action::Resume,
            Request::Docker { .. } => Action::Docker(containers),
            Request::Record
            | Request::Mark
            | Request::StopRecord
            | Request::AutoEnable
            | Request::AutoDisable
            | Request::LogFolder => {
                let result = match request {
                    Request::Mark => self.diagnostics.mark(),
                    Request::Record => self.command(menu::RECORD),
                    Request::StopRecord => self.command(menu::STOP_RECORD),
                    Request::AutoEnable => self.diagnostics.set_auto(true),
                    Request::AutoDisable => self.diagnostics.set_auto(false),
                    Request::LogFolder => self.diagnostics.folder(),
                    _ => unreachable!(),
                };
                answer.send(result.map(|_| self.ui_state()));
                return;
            }
            Request::Choose { .. } => match selection {
                Some(group) => Action::Choose(group),
                None => Action::Clear,
            },
            Request::Work => Action::Work,
            Request::Game => Action::Game,
            Request::Theme => {
                let result = self
                    .popup
                    .as_mut()
                    .ok_or_else(|| "Меню недоступно.".to_string())
                    .and_then(|p| p.switch_theme())
                    .map(|_| self.ui_state());
                answer.send(result);
                return;
            }
            Request::Relieve
            | Request::CancelPriority { .. }
            | Request::ReleaseLoad { .. }
            | Request::Trace { .. }
            | Request::Servers
            | Request::Outside
            | Request::AppList
            | Request::Recent { .. }
            | Request::History { .. }
            | Request::ConfirmServer { .. }
            | Request::Pulse { .. }
            | Request::Status
            | Request::Projects
            | Request::Containers
            | Request::ContainerStats => {
                unreachable!()
            }
        };
        self.ui_apply(action, answer);
    }

    fn ui_apply(&mut self, action: Action, answer: Answer) {
        // Only submit when the queue was empty. The next ordered Updated
        // reply is ours even if a hotkey arrives while the worker is busy.
        match self.send(Command::Apply(action)) {
            Ok(()) => self.panel.connection.as_mut().unwrap().reply = Some(answer),
            Err(e) => answer.send(Err(e)),
        }
    }

    pub fn ui_complete(&mut self) {
        if let Some(reply) = self.panel.connection.as_mut().and_then(|c| c.reply.take()) {
            if let Some(err) = self.state.error.clone() {
                reply.send(Err(err))
            } else {
                reply.send(Ok(self.ui_state()))
            }
        }
    }
}
