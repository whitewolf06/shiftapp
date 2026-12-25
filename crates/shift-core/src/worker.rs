use crate::{
    projects::{self, Project},
    session::{Action, Session, State},
    window,
};
use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
};

pub enum Command {
    Apply(Action),
    List,
    BuildsChanged,
}
pub enum Reply {
    Updated(State),
    Observed(State),
    List(Result<Vec<Project>, String>),
}

pub struct Worker {
    tx: Option<Arc<Sender<Command>>>,
    rx: Receiver<Reply>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn start(mut session: Session, address: isize) -> Result<Self, String> {
        let (tx, commands) = mpsc::channel();
        let tx = Arc::new(tx);
        // The monitor must not keep the worker alive while Worker::drop joins it.
        let inbox = Arc::downgrade(&tx);
        session.on_builds = Some(Arc::new(move || {
            if let Some(tx) = inbox.upgrade() {
                let _ = tx.send(Command::BuildsChanged);
            }
        }));
        let (results, rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("profiles".into())
            .spawn(move || {
                loop {
                    let command = if let Some(timeout) = session.poll_after() {
                        match commands.recv_timeout(timeout) {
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
                        Command::Apply(action) => {
                            let saves_incident = matches!(action, Action::ReportWorkLag(_));
                            let state = session.apply(action);
                            if saves_incident && state.error.is_none() {
                                window::notify(address, window::GUARD_SAVE);
                            }
                            Reply::Updated(state)
                        }
                        Command::BuildsChanged => match session.observe_builds() {
                            Some(state) => Reply::Observed(state),
                            None => continue,
                        },
                        Command::List => {
                            // Sampling and filesystem latency must never queue ahead of
                            // a hotkey or restoration on the single profile writer.
                            let output = results.clone();
                            match thread::Builder::new()
                                .name("inventory".into())
                                .spawn(move || {
                                    let reply = Reply::List(projects::snapshot());
                                    if output.send(reply).is_ok() {
                                        window::wake(address);
                                    }
                                }) {
                                Ok(_) => continue,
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
