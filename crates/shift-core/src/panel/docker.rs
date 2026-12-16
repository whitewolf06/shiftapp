use super::bridge::Answer;
use crate::docker::{self, Choice, Container, Entry};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

#[derive(Default)]
pub(super) struct DockerCatalog {
    loading: AtomicBool,
    list: Mutex<Vec<Container>>,
}

impl DockerCatalog {
    pub fn load(self: &Arc<Self>, answer: Answer) {
        if self.loading.swap(true, Ordering::AcqRel) {
            answer.send(Err("Список Docker уже обновляется.".into()));
            return;
        }
        self.list.lock().unwrap().clear();
        let catalog = self.clone();
        // The process picker and mode hotkeys never wait for Docker inventory.
        let request = Arc::new(Mutex::new(Some(answer)));
        let reply = request.clone();
        if let Err(e) = thread::Builder::new()
            .name("docker-list".into())
            .spawn(move || {
                let result = docker::list().and_then(|items| {
                    let data = serde_json::to_value(&items).map_err(|e| e.to_string())?;
                    *catalog.list.lock().unwrap() = items;
                    Ok(data)
                });
                catalog.loading.store(false, Ordering::Release);
                reply.lock().unwrap().take().unwrap().send(result);
            })
        {
            self.loading.store(false, Ordering::Release);
            request
                .lock()
                .unwrap()
                .take()
                .unwrap()
                .send(Err(e.to_string()));
        }
    }

    pub fn choose(&self, items: &[Choice]) -> Result<Vec<Entry>, String> {
        docker::select(&self.list.lock().unwrap(), items)
    }
}
