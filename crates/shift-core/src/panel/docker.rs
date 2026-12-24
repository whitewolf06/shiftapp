use super::bridge::Answer;
use crate::docker::{self, Choice, Container, Entry, stats::Monitor};
use serde_json::Value;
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
    sampling: AtomicBool,
    current: Mutex<Option<Arc<Inventory>>>,
}

struct Inventory {
    list: Vec<Container>,
    monitor: Mutex<Monitor>,
}

impl DockerCatalog {
    pub fn load(self: &Arc<Self>, answer: Answer) {
        if self.loading.swap(true, Ordering::AcqRel) {
            answer.send(Err("Список Docker уже обновляется.".into()));
            return;
        }
        *self.current.lock().unwrap() = None;
        self.run(
            answer,
            |catalog| {
                let items = docker::list()?;
                let data = serde_json::to_value(&items).map_err(|e| e.to_string())?;
                *catalog.current.lock().unwrap() = Some(Arc::new(Inventory {
                    list: items.into_iter().map(|item| item.container).collect(),
                    monitor: Mutex::default(),
                }));
                Ok(data)
            },
            |catalog| &catalog.loading,
        );
    }

    pub fn stats(self: &Arc<Self>, answer: Answer) {
        let Some(current) = self.current.lock().unwrap().clone() else {
            answer.send(Err("Обнови список контейнеров.".into()));
            return;
        };
        if self.sampling.swap(true, Ordering::AcqRel) {
            answer.send(Err("Статистика Docker уже обновляется.".into()));
            return;
        }
        self.run(
            answer,
            move |catalog| {
                let frame = current.monitor.lock().unwrap().sample(&current.list)?;
                if !catalog
                    .current
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_some_and(|i| Arc::ptr_eq(i, &current))
                {
                    return Err("Список Docker обновился. Ждём свежие данные.".into());
                }
                serde_json::to_value(frame).map_err(|e| e.to_string())
            },
            |catalog| &catalog.sampling,
        );
    }

    fn run(
        self: &Arc<Self>,
        answer: Answer,
        query: impl FnOnce(&Self) -> Result<Value, String> + Send + 'static,
        flag: fn(&Self) -> &AtomicBool,
    ) {
        let catalog = self.clone();
        // The process picker and mode hotkeys never wait for Docker inventory.
        let request = Arc::new(Mutex::new(Some(answer)));
        let reply = request.clone();
        if let Err(e) = thread::Builder::new()
            .name("docker-query".into())
            .spawn(move || {
                let result = query(&catalog);
                flag(&catalog).store(false, Ordering::Release);
                reply.lock().unwrap().take().unwrap().send(result);
            })
        {
            flag(self).store(false, Ordering::Release);
            request
                .lock()
                .unwrap()
                .take()
                .unwrap()
                .send(Err(e.to_string()));
        }
    }

    pub fn choose(&self, items: &[Choice]) -> Result<Vec<Entry>, String> {
        let current = self.current.lock().unwrap();
        docker::select(current.as_ref().map_or(&[], |i| i.list.as_slice()), items)
    }
}
