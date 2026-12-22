//! On-demand counters. No stream, CLI, timer or writes to container state.
pub(crate) mod outside;
pub(crate) mod recording;
use super::{Container, api};
use crate::diagnostics::wsl::WslMeter;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
struct Sample {
    id: String,
    cpu_stats: Option<Cpu>,
    memory_stats: Option<Memory>,
}

#[derive(Deserialize)]
struct Cpu {
    cpu_usage: Usage,
    system_cpu_usage: u64,
    online_cpus: u32,
}

#[derive(Deserialize)]
struct Usage {
    total_usage: u64,
}

#[derive(Deserialize)]
struct Memory {
    usage: Option<u64>,
    stats: Option<Cache>,
}

#[derive(Deserialize)]
struct Cache {
    total_inactive_file: Option<u64>,
    inactive_file: Option<u64>,
}

impl Memory {
    // Mirror Docker CLI's Linux working set on cgroup v1 and v2.
    fn working_set(&self) -> Option<u64> {
        let used = self.usage?;
        let cache = self
            .stats
            .as_ref()
            .and_then(|s| s.total_inactive_file.or(s.inactive_file));
        Some(used - cache.filter(|&n| n < used).unwrap_or(0))
    }
}

struct Baseline {
    started: String,
    at: Instant,
    cpu: Cpu,
}

impl Baseline {
    fn percent(&self, previous: &Self) -> Option<f64> {
        let span = self.at.checked_duration_since(previous.at)?;
        let online = self.cpu.online_cpus;
        if self.started != previous.started
            || online == 0
            || online != previous.cpu.online_cpus
            || !(Duration::from_millis(250)..=Duration::from_secs(6)).contains(&span)
        {
            return None;
        }
        let system = self
            .cpu
            .system_cpu_usage
            .checked_sub(previous.cpu.system_cpu_usage)?;
        let used = self
            .cpu
            .cpu_usage
            .total_usage
            .checked_sub(previous.cpu.cpu_usage.total_usage)?;
        // Each online CPU contributes to the Linux system counter.
        (system > 0).then(|| used as f64 * 100.0 * f64::from(online) / system as f64)
    }
}

#[derive(Serialize)]
pub(crate) struct Item<'a> {
    id: &'a str,
    started: &'a str,
    cpu: Option<f64>,
    ram: Option<u64>,
}

#[derive(Serialize)]
pub(crate) struct Frame<'a> {
    items: Vec<Item<'a>>,
    wsl_cpu: Option<f64>,
    wsl_ram: Option<u64>,
    processors: u32,
}

#[derive(Default)]
pub(crate) struct Monitor {
    previous: HashMap<String, Baseline>,
    wsl: WslMeter,
}

fn parse(id: &str, bytes: &[u8]) -> Option<Sample> {
    let sample: Sample = serde_json::from_slice(bytes).ok()?;
    (sample.id == id).then_some(sample)
}

type Samples = HashMap<String, (Sample, Instant)>;

fn read(ids: &[&str], deadline: Instant) -> Result<Samples, String> {
    let next = AtomicUsize::new(0);
    let mut samples = HashMap::new();
    let worker = || {
        let mut results = Vec::new();
        while Instant::now() < deadline {
            let Some(&id) = ids.get(next.fetch_add(1, Ordering::Relaxed)) else {
                break;
            };
            if let Some(s) = api::counters(id, deadline).and_then(|b| parse(id, &b)) {
                results.push((id.to_owned(), (s, Instant::now())));
            }
        }
        results
    };
    thread::scope(|scope| -> Result<(), String> {
        let mut jobs = Vec::new();
        for _ in 0..ids.len().min(6) {
            jobs.push(
                thread::Builder::new()
                    .spawn_scoped(scope, worker)
                    .map_err(|_| "Не удалось запустить сбор статистики Docker.")?,
            );
        }
        for job in jobs {
            samples.extend(job.join().map_err(|_| "Сбор статистики Docker прерван.")?);
        }
        Ok(())
    })?;
    if Instant::now() >= deadline {
        return Err("Docker долго отвечает. Повторим замер.".into());
    }
    Ok(samples)
}

impl Monitor {
    pub(crate) fn sample<'a>(&mut self, list: &'a [Container]) -> Result<Frame<'a>, String> {
        // Never report the old total if containers appeared, stopped or paused elsewhere.
        let deadline = Instant::now() + Duration::from_secs(3);
        let ids = list
            .iter()
            .filter(|c| c.running)
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>();
        let samples = match api::check_members(list).and_then(|()| read(&ids, deadline)) {
            Ok(result) => result,
            Err(reason) => {
                *self = Self::default();
                return Err(reason);
            }
        };
        let (wsl_cpu, wsl_ram) = self.wsl.sample();
        Ok(Frame {
            items: self.combine(list, samples),
            wsl_cpu,
            wsl_ram,
            processors: crate::targets::processors(),
        })
    }

    fn combine<'a>(&mut self, list: &'a [Container], mut samples: Samples) -> Vec<Item<'a>> {
        let previous = std::mem::take(&mut self.previous);
        list.iter()
            .map(|c| {
                let mut item = Item {
                    id: &c.id,
                    started: &c.started,
                    cpu: None,
                    ram: None,
                };
                if let Some((sample, at)) = samples.remove(&c.id) {
                    item.ram = sample.memory_stats.as_ref().and_then(Memory::working_set);
                    if let Some(cpu) = sample.cpu_stats {
                        let now = Baseline {
                            started: c.started.clone(),
                            at,
                            cpu,
                        };
                        item.cpu = previous.get(&c.id).and_then(|old| now.percent(old));
                        self.previous.insert(c.id.clone(), now);
                    }
                }
                item
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
