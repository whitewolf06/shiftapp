use crate::{
    session::{Action, Session, State},
    targets::{self, Candidate},
    window,
};
use std::{
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
};

pub enum Command {
    Apply(Action),
    List,
}
pub enum Reply {
    Updated(State),
    List(Result<Vec<Candidate>, String>),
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
                while let Ok(command) = commands.recv() {
                    let answer = match command {
                        Command::Apply(action) => Reply::Updated(session.apply(action)),
                        Command::List => Reply::List(targets::list()),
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
