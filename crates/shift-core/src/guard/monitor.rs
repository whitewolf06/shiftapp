use super::{Sample, disk, history, now_ms};
use crate::{agent_hub::Dashboard, popup::Meters, window};
use std::{
    path::Path,
    sync::mpsc::{self, Sender, SyncSender},
    thread,
    time::Duration,
};

pub struct Monitor {
    stop: Sender<()>,
    save: SyncSender<()>,
    address: isize,
}
impl Monitor {
    pub fn changed(&self) {
        let _ = self.save.try_send(());
        window::notify(self.address, window::PRESSURE);
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

pub fn start(view: Dashboard, dir: &Path, address: isize) -> Result<Monitor, String> {
    let (tx, stop) = mpsc::channel();
    let (save, rx) = mpsc::sync_channel(1);
    let writer = view.clone();
    let folder = dir.to_owned();
    thread::Builder::new()
        .name("incident-log".into())
        .spawn(move || {
            match history::read(&folder) {
                Ok(events) => writer.guard_restore(events),
                Err(_) => writer.guard_io(true),
            }
            history::writer(&folder, rx, writer);
        })
        .map_err(|e| e.to_string())?;
    let monitor = Monitor {
        stop: tx,
        save: save.clone(),
        address,
    };
    thread::Builder::new()
        .name("overload".into())
        .spawn(move || {
            let mut meters = Meters::default();
            meters.sample();
            let mut disk = disk::Query::open();
            let mut misses = 0;
            while matches!(
                stop.recv_timeout(Duration::from_secs(2)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                let drive = disk.as_ref().and_then(disk::Query::read);
                misses = if drive.is_none() { misses + 1 } else { 0 };
                if misses >= 30 {
                    disk = disk::Query::open();
                    misses = 0;
                }
                // One outstanding message at most. Never wait for a stalled UI thread.
                let (lag_ms, post) = view.probe();
                if post && !window::notify(address, window::PROBE) {
                    view.acknowledge();
                }
                let sample = Sample {
                    cpu: meters.sample().0,
                    free_mib: meters.available_mib(),
                    disk: drive,
                    lag_ms,
                };
                if view.guard_update(sample, now_ms()) {
                    let _ = save.try_send(());
                    window::notify(address, window::PRESSURE);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(monitor)
}
