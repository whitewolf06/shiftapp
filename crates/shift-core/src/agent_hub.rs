//! Local control lives in the tray. MCP clients can ask for resources, never change the mode.
mod journal;
#[cfg(test)]
mod tests;
use crate::guard::{self, Events, Guard, Sample};
use crate::popup::Meters;
use serde_json::{Value, json};
use shift_core::agents::{
    AwakeAction, Budget, Command, Load, Packet, Settings, channel::Server, label,
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Live {
    awake: crate::awake::Timer,
    settings: Settings,
    budget: Budget,
    guard: Guard,
    error: bool,
}

#[derive(Clone, Default)]
pub struct Dashboard(Arc<Mutex<Live>>);

impl Dashboard {
    pub fn awake(&self) -> crate::awake::Status {
        self.lock().awake.status()
    }
    pub fn change_awake(&self, action: &AwakeAction) -> Result<crate::awake::Status, &'static str> {
        self.lock().awake.change(action)
    }
    pub fn configure_guard(&self, cfg: guard::Settings) {
        let mut live = self.lock();
        let Live { guard, budget, .. } = &mut *live;
        guard.configure(cfg, budget);
    }
    pub fn protection(&self) -> guard::Settings {
        self.lock().guard.settings
    }
    pub fn key_registered(&self, registered: bool) {
        self.lock().guard.key_registered = registered;
    }
    pub fn manual_prompt(&self) -> guard::Incident {
        let live = self.lock();
        live.guard.manual_prompt(guard::now_ms(), live.budget.game)
    }
    pub fn report_lag(&self, prompt: guard::Incident) -> u64 {
        self.lock().guard.report_lag(prompt)
    }
    pub fn reset_load(&self) -> Option<guard::Incident> {
        let mut live = self.lock();
        let Live { guard, budget, .. } = &mut *live;
        guard.manual(budget, guard::now_ms())
    }
    pub fn answer(&self, id: u64, yes: bool) -> bool {
        let mut live = self.lock();
        let Live { guard, budget, .. } = &mut *live;
        guard.decide(budget, id, yes)
    }
    pub fn release_load(&self, id: u64) -> bool {
        let mut live = self.lock();
        let Live { guard, budget, .. } = &mut *live;
        if guard.stage().is_none() || guard.rows[0].at_ms != id {
            return false;
        }
        guard.release(budget, guard::now_ms());
        true
    }
    pub fn trace(&self, id: u64) -> Result<Value, String> {
        let live = self.lock();
        live.guard
            .rows
            .iter()
            .find(|r| r.at_ms == id)
            .map(|row| json!(row.trace))
            .ok_or_else(|| "Этой записи больше нет в журнале.".to_owned())
    }
    pub fn set_work_cpu_target(&self, target: u32) {
        self.lock().budget.set_work_cpu_target(target);
    }
    pub fn lag_feedback(&self, id: u64) -> Option<guard::LagFeedback> {
        self.lock().guard.lag_feedback(id)
    }
    pub fn record_lag_feedback(&self, id: u64, feedback: guard::LagFeedback) {
        self.lock().guard.record_lag_feedback(id, feedback);
    }
    pub fn active_incident(&self) -> Option<(u64, guard::Stage)> {
        let live = self.lock();
        Some((live.guard.rows.front()?.at_ms, live.guard.stage()?))
    }
    pub fn disk(&self) -> Option<(Instant, crate::guard::Disk)> {
        self.lock().guard.disk()
    }

    pub fn cancel_priority(&self, id: &str) -> bool {
        self.lock().budget.cancel_priority(id)
    }
    pub fn watch_queue(&self, address: isize) {
        self.lock().budget.on_queue_result(move || {
            crate::window::notify(address, crate::window::QUEUE_RESULT);
        });
    }
    pub fn queue_result(&self) -> Option<String> {
        self.lock().budget.take_queue_result()
    }
    pub fn guard_update(&self, sample: Sample, now: u64) -> bool {
        let mut live = self.lock();
        live.awake.tick();
        let enabled = live.settings.enabled;
        let Live { guard, budget, .. } = &mut *live;
        let changed = guard.update(sample, budget, now);
        if enabled && budget.has_live_priority() {
            let load = sample
                .cpu
                .zip(sample.free_mib)
                .and_then(|(cpu_percent, free_mib)| {
                    let cores = std::thread::available_parallelism().ok()?.get() as u32;
                    Some(Load {
                        cpu_percent,
                        free_mib,
                        cores,
                    })
                });
            budget.tick_priority(load, Instant::now());
        }
        changed
    }
    pub fn guard_restore(&self, rows: Events) {
        let mut live = self.lock();
        live.guard.rows.extend(rows);
        live.guard.rows.truncate(32);
    }
    pub fn guard_events(&self) -> Events {
        self.lock().guard.rows.clone()
    }
    pub fn guard_io(&self, error: bool) {
        self.lock().guard.error = error;
    }
    pub fn notice(&self) -> Option<String> {
        self.lock().guard.notice.take()
    }
    fn lock(&self) -> MutexGuard<'_, Live> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn enabled(&self) -> bool {
        self.lock().settings.enabled
    }
    pub fn snapshot(&self) -> Value {
        self.panel_snapshot(true)
    }

    pub fn panel_snapshot(&self, details: bool) -> Value {
        let live = self.lock();
        if !details {
            return json!({"enabled":live.settings.enabled,"log":live.settings.log,
                "log_error":live.error,"work_cpu_target":live.budget.work_cpu_target(),"rows":[], "guard":live.guard.snapshot(1), "executable":null});
        }
        let exe = std::env::current_exe()
            .ok()
            .map(|f| f.with_file_name("shift-mcp.exe"));
        json!({"enabled":live.settings.enabled,"log":live.settings.log,
            "log_error":live.error,"work_cpu_target":live.budget.work_cpu_target(),"rows":live.budget.rows(Instant::now()),
            "priority":live.budget.priority_rows(),
            "guard":live.guard.snapshot(32), "executable":exe})
    }
}

#[derive(Default)]
pub struct Hub {
    pub view: Dashboard,
    server: Option<Server>,
    pub game: bool,
}

impl Hub {
    pub fn restrict(&self, game: bool) {
        self.view.lock().budget.game = game;
    }
    pub fn configure(&mut self, dir: &Path, cfg: Settings) -> Result<(), String> {
        if !cfg.enabled {
            let mut live = self.view.lock();
            live.settings.enabled = false;
            self.server = None;
            live.budget.clear();
        } else if self.server.is_none() {
            let mut worker = Worker {
                dashboard: self.view.clone(),
                dir: dir.to_owned(),
                cache: None,
            };
            self.server = Some(
                Server::start(dir, move |p| worker.process(p))
                    .map_err(|e| format!("Не удалось открыть канал для агентов. {e}"))?,
            );
        }
        let mut live = self.view.lock();
        live.settings = cfg;
        live.error = false;
        Ok(())
    }

    pub fn settings(&self) -> Settings {
        self.view.lock().settings
    }
}

struct Worker {
    dashboard: Dashboard,
    dir: PathBuf,
    cache: Option<(Instant, Load)>,
}

impl Worker {
    fn load(&mut self) -> Option<Load> {
        if let Some((at, load)) = self.cache
            && at.elapsed() < Duration::from_secs(2)
        {
            return Some(load);
        }
        let mut meters = Meters::default();
        meters.sample();
        thread::sleep(Duration::from_millis(250));
        let cpu_percent = meters.sample().0?;
        let load = Load {
            cpu_percent,
            free_mib: meters.available_mib()?,
            cores: std::thread::available_parallelism().ok()?.get() as u32,
        };
        self.cache = Some((Instant::now(), load));
        Some(load)
    }

    fn process(&mut self, p: Packet) -> Value {
        if let Command::Awake { change } = &p.command {
            let mut live = self.dashboard.lock();
            if !live.settings.enabled {
                return json!({"error":"disabled"});
            }
            if !label(&p.owner) || !label(&p.agent) {
                return json!({"error":"invalid_label"});
            }
            return match live.awake.change(change) {
                Ok(status) => json!({"awake": status}),
                Err(error) => json!({"error":error}),
            };
        }
        let load = if matches!(
            p.command,
            Command::Release { .. }
                | Command::Bind { .. }
                | Command::Finish { .. }
                | Command::Claim
        ) {
            None
        } else {
            self.load()
        };
        // One listener makes decisions serially. The UI mutex never covers sampling or disk I/O.
        let (level, result) = {
            let mut live = self.dashboard.lock();
            if !live.settings.enabled {
                return json!({"error":"disabled"});
            }
            match live.budget.handle(&p, load, Instant::now()) {
                Ok(mut reply) => {
                    if reply["ticket"].is_string() {
                        reply["runner"] = json!(
                            std::env::current_exe()
                                .ok()
                                .map(|path| path.with_file_name("shift-mcp.exe"))
                        );
                        reply["launch"] = json!(
                            "Use runner --run <ticket> -- <executable> <args> once for this reservation. Apply the worker limit. On failure do not bypass; release in finally."
                        );
                    }
                    reply["guard"] = live.guard.snapshot(2);
                    if matches!(p.command, Command::Status) {
                        reply["awake"] = json!(live.awake.status());
                    }
                    (live.settings.log, reply)
                }
                Err(e) => return json!({"error":e}),
            }
        };
        if journal::record(&self.dir, level, &p, &result, load).is_err() {
            self.dashboard.lock().error = true;
        }
        result
    }
}
