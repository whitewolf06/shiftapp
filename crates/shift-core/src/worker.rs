use crate::{
    forgotten::{self, Finding},
    projects::{self, Project},
    session::{Action, Session, State},
    window,
};
use std::{
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
};

pub enum Command {
    Apply(Action),
    List,
    Review,
}
pub enum Reply {
    Updated(State),
    Observed(State),
    List(Result<Vec<Project>, String>),
    Review(Result<Vec<Finding>, String>),
}

pub struct Worker {
    tx: Option<Sender<Command>>,
    rx: Receiver<Reply>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn start(mut session: Session, address: isize) -> Result<Self, String> {
        let (tx, commands) = mpsc::channel();
        let (results, rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("profiles".into())
            .spawn(move || {
                loop {
                    let command = if session.watching() {
                        match commands.recv_timeout(std::time::Duration::from_millis(160)) {
                            Ok(command) => command,
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                if let Some(state) = session.observe()
                                    && (results.send(Reply::Observed(state)).is_err()
                                        || !window::wake(address))
                                {
                                    break;
                                }
                                continue;
                            }
                        }
                    } else if let Ok(command) = commands.recv() {
                        command
                    } else {
                        break;
                    };
                    let answer = match command {
                        Command::Apply(action) => Reply::Updated(session.apply(action)),
                        Command::List | Command::Review => {
                            let review = matches!(command, Command::Review);
                            // Sampling and filesystem latency must never queue ahead of
                            // a hotkey or restoration on the single profile writer.
                            let output = results.clone();
                            match thread::Builder::new()
                                .name("inventory".into())
                                .spawn(move || {
                                    let reply = if review {
                                        Reply::Review(forgotten::scan())
                                    } else {
                                        Reply::List(projects::snapshot())
                                    };
                                    if output.send(reply).is_ok() {
                                        window::wake(address);
                                    }
                                }) {
                                Ok(_) => continue,
                                Err(e) if review => Reply::Review(Err(e.to_string())),
                                Err(e) => Reply::List(Err(e.to_string())),
                            }
                        }
                    };
                    let finished = matches!(&answer,Reply::Updated(state) if state.closing);
                    if results.send(answer).is_err() || !window::wake(address) || finished {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            tx: Some(tx),
            rx,
            thread: Some(thread),
        })
    }

    pub fn send(&self, command: Command) -> Result<(), String> {
        self.tx
            .as_ref()
            .ok_or("Ядро завершает работу.")?
            .send(command)
            .map_err(|_| "Не удалось передать команду ядру.".into())
    }

    pub fn receive(&self) -> Option<Reply> {
        self.rx.try_recv().ok()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
