#![windows_subsystem = "windows"]
mod approval;
mod config;
mod forgotten;
mod icons;
mod menu;
mod projects;
mod session;
mod targets;
mod tcp;
mod tray;
mod window;
mod worker;

use config::Config;
use session::{Action, Session, State};
use tray::Tray;
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{MSG, WM_COMMAND, WM_HOTKEY},
};
use worker::{Command, Reply, Worker};

fn main() {
    let mut args = std::env::args_os().skip(1).peekable();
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
    worker: Worker,
    state: State,
    sequence: u64,
    pending: usize,
    exiting: bool,
}

fn run(config: Config) -> Result<(), String> {
    let _lock = config.lock()?;
    let (session, state) = Session::open(&config);
    let window = window::Window::create()?;
    let tray = Tray::register(window.0, config.test_shift)?;
    let worker = Worker::start(session, window.0.0 as isize)?;
    let mut app = App {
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
        self.tray
            .update(&self.state, self.pending > 0, !self.config.test);
        if self.config.test {
            self.config.report(
                self.sequence,
                &serde_json::json!({
                    "pid":std::process::id(),
                    "hwnd":self.hwnd.0 as isize,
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
        self.tray.update(&self.state, true, false);
        Ok(())
    }

    fn command(&mut self, id: usize) -> Result<(), String> {
        let action = match id {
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
            // Production menu actions come from the ID returned by TrackPopupMenu.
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
                self.command(menu::open(self.hwnd, &self.state, &self.tray)?)?;
            }
            _ => {}
        }
        Ok(false)
    }
}
