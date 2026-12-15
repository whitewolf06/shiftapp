#![windows_subsystem = "windows"]
mod approval;
mod config;
mod forgotten;
mod icons;
mod menu;
mod popup;
mod projects;
mod session;
mod targets;
mod tcp;
mod tray;
mod window;
mod worker;

use config::Config;
use popup::{Item, Popup};
use session::{Action, Session, State};
use tray::Tray;
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{MSG, WM_COMMAND, WM_HOTKEY},
};
use worker::{Command, Reply, Worker};

fn main() {
    let mut args = std::env::args_os().skip(1).peekable();
    if args.peek().is_some_and(|a| a == "--font-license") {
        println!(
            "{}\n{}",
            include_str!("../assets/fonts/OFL.txt"),
            include_str!("../assets/fonts/Onest-OFL.txt")
        );
        return;
    }
    if let Some(mode @ ("--list-projects" | "--list-forgotten")) =
        args.peek().and_then(|a| a.to_str())
    {
        let output = if mode == "--list-forgotten" {
            forgotten::scan().and_then(print_json)
        } else {
            projects::snapshot().and_then(print_json)
        };
        if let Err(error) = output {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    if args.peek().is_some_and(|arg| arg == "--demo-child") {
        use std::io::Read;
        let _ = std::io::stdin().read(&mut [0u8]);
        return;
    }
    let test = std::env::args_os().any(|a| a == "--test-dir");
    if let Err(e) = Config::parse(args).and_then(run) {
        if test {
            eprintln!("{e}");
        } else {
            window::error(&e);
        }
        std::process::exit(1);
    }
}

fn print_json(items: impl serde::Serialize) -> Result<(), String> {
    serde_json::to_writer(std::io::stdout().lock(), &items).map_err(|e| e.to_string())
}

struct App {
    config: Config,
    hwnd: HWND,
    tray: Tray,
    popup: Option<Popup>,
    worker: Worker,
    state: State,
    sequence: u64,
    pending: usize,
    exiting: bool,
}

fn run(config: Config) -> Result<(), String> {
    let _lock = config.lock()?;
    let (session, state) = Session::open(&config);
    // SAFETY: request per-monitor scaling before creating any application HWND.
    // A process whose host has already set DPI awareness keeps its existing context.
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let window = window::Window::create()?;
    let tray = Tray::register(window.0, config.test_shift)?;
    let worker = Worker::start(session, window.0.0 as isize)?;
    let popup = Popup::create(window.0, &config);
    let mut app = App {
        popup,
        config,
        hwnd: window.0,
        tray,
        worker,
        state,
        sequence: 0,
        pending: 0,
        exiting: false,
    };
    app.refresh()?;
    window.dispatch(|message| app.handle(message))
}

impl App {
    fn refresh(&mut self) -> Result<(), String> {
        if let Some(popup) = &self.popup {
            popup.refresh(&self.state, self.pending > 0)
        }
        self.tray
            .update(&self.state, self.pending > 0, !self.config.test);
        if self.config.test {
            self.config.report(
                self.sequence,
                &serde_json::json!({
                    "pid":std::process::id(),
                    "hwnd":self.hwnd.0 as isize,
                    "popup_hwnd":self.popup.as_ref().map(|p|p.hwnd.0 as isize),
                    "mode":if self.state.active {"game"}else{"work"},
                    "target_pid":self.state.target,
                    "targets":self.state.members.iter().map(|m|m.0).collect::<Vec<_>>(),
                    "pending_count":self.state.pending_count,
                    "hotkey_registered":self.tray.keys[0],
                    "keys":self.tray.keys,
                    "test_shift":self.config.test_shift,
                    "tray":self.tray.installed,
                    "error":self.state.error,
                    "sequence":self.sequence
                }),
            )?;
        }
        Ok(())
    }

    fn send(&mut self, command: Command) -> Result<(), String> {
        if self.exiting {
            return Ok(());
        }
        self.exiting = matches!(command, Command::Apply(Action::Exit));
        self.worker.send(command)?;
        self.pending += 1;
        if let Some(popup) = &self.popup {
            if self.exiting {
                popup.close()
            } else {
                popup.refresh(&self.state, true)
            }
        }
        self.tray.update(&self.state, true, false);
        Ok(())
    }

    fn command(&mut self, id: usize) -> Result<(), String> {
        let action = match id {
            menu::THEME => {
                if let Some(panel) = &mut self.popup
                    && let Err(e) = panel.switch_theme()
                {
                    self.state.error = Some(e);
                    return self.refresh();
                }
                return Ok(());
            }
            menu::WORK => Action::Work,
            menu::GAME => Action::Game,
            menu::TOGGLE => Action::Toggle,
            menu::DEMO => Action::Demo,
            menu::CLEAR => Action::Clear,
            menu::EXIT => Action::Exit,
            menu::PICK => return self.send(Command::List),
            menu::REVIEW => return self.send(Command::Review),
            _ => return Ok(()),
        };
        self.send(Command::Apply(action))
    }

    fn panel_action(&mut self) -> Result<(), String> {
        let Some(item) = self.popup.as_ref().and_then(Popup::take) else {
            return Ok(());
        };
        if self.exiting || self.pending > 0 {
            return Ok(());
        }
        let cmd = match item {
            Item::Work => menu::WORK,
            Item::Game if self.state.target.is_some() => menu::GAME,
            Item::Projects => menu::PICK,
            Item::Review => menu::REVIEW,
            Item::Group => menu::group(self.hwnd, &self.state)?,
            Item::More => menu::open(
                self.hwnd,
                &self.state,
                &self.tray,
                self.popup.as_ref().map(Popup::light),
            )?,
            Item::Exit => menu::EXIT,
            _ => return Ok(()),
        };
        self.command(cmd)
    }

    fn handle(&mut self, msg: &MSG) -> Result<bool, String> {
        match msg.message {
            window::REPLY => {
                let Some(reply) = self.worker.receive() else {
                    return Ok(false);
                };
                self.pending -= 1;
                match reply {
                    Reply::Updated(state) => {
                        self.state = state;
                        self.sequence += 1;
                        if self.state.closing {
                            if !self.config.test
                                && let Some(e) = &self.state.error
                            {
                                window::error(e);
                            }
                            return Ok(true);
                        }
                    }
                    Reply::Review(result) => match result {
                        Ok(findings) if !self.exiting && self.pending == 0 => {
                            if let Some(approval) = menu::review(
                                self.hwnd,
                                findings,
                                self.state.active,
                                self.config.test,
                            )? {
                                self.send(Command::Apply(Action::Finish(approval)))?;
                            }
                        }
                        Ok(_) => {}
                        Err(e) => self.state.error = Some(e),
                    },
                    Reply::List(result) => match result {
                        Ok(list) if !self.exiting && self.pending == 0 => {
                            if let Some(selection) = menu::choose(self.hwnd, &list, &self.state)? {
                                self.send(Command::Apply(Action::Choose(selection)))?;
                            }
                        }
                        Ok(_) => {}
                        Err(e) => self.state.error = Some(e),
                    },
                }
                self.refresh()?;
            }
            window::CLOSE => self.command(menu::EXIT)?,
            window::EXPLORER => {
                self.tray.install()?;
                self.refresh()?;
            }
            window::PANEL_ACTION => self.panel_action()?,
            // Only isolated automation accepts WM_COMMAND. A production action
            // comes from the popup's internal slot or the native menu result.
            WM_COMMAND if self.config.test => self.command(msg.wParam.0)?,
            WM_HOTKEY if self.tray.handles(msg.wParam) => {
                let key = msg.wParam.0 as i32;
                self.command(match key {
                    tray::GAME => menu::GAME,
                    tray::WORK => menu::WORK,
                    _ => menu::TOGGLE,
                })?;
            }
            window::TRAY_EVENT if self.tray.menu_event(msg.lParam) && self.pending == 0 => {
                let opened = self
                    .popup
                    .as_mut()
                    .is_some_and(|panel| panel.toggle(&self.state, self.tray.anchor(msg.wParam)));
                if !opened {
                    self.command(menu::open(self.hwnd, &self.state, &self.tray, None)?)?;
                }
            }
            _ => {}
        }
        Ok(false)
    }
}
