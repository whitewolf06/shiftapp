//! One read-only source for diagnostics, independent of the panel's inventory.
use super::{Baseline, HashMap, Memory, Samples, api, read};
use std::{
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_secs(2);
const BACKOFF: Duration = Duration::from_secs(8);
const MAX_ITEMS: usize = 256;

pub(crate) struct Feed {
    samples: mpsc::Receiver<(Instant, String)>,
    // Dropping the last sender wakes the sampler, including during backoff.
    _stop: mpsc::Sender<()>,
}

impl Feed {
    pub fn start() -> Self {
        let (send, samples) = mpsc::sync_channel(1);
        let (stop, done) = mpsc::channel();
        // A quick stop/start can leave one exchange draining. Never overlap it
        // or attach its response to the new recording.
        static POLL: Mutex<()> = Mutex::new(());
        let _ = thread::Builder::new()
            .name("docker-recording".into())
            .spawn(move || {
                let Ok(_guard) = POLL.lock() else { return };
                let mut previous = HashMap::new();
                let mut delay = Duration::ZERO;
                while done.recv_timeout(delay) == Err(mpsc::RecvTimeoutError::Timeout) {
                    let start = Instant::now();
                    let frame = poll(&mut previous).unwrap_or_else(|_| {
                        previous.clear();
                        "unavailable".into()
                    });
                    delay = if frame == "unavailable" {
                        BACKOFF
                    } else {
                        INTERVAL
                            .saturating_sub(start.elapsed())
                            .max(Duration::from_millis(250))
                    };
                    if send.send((Instant::now(), frame)).is_err() {
                        break;
                    }
                }
            });
        Self {
            samples,
            _stop: stop,
        }
    }

    pub fn take(&self, start: Instant) -> (Option<u64>, Option<String>) {
        match self.samples.try_recv() {
            Ok((at, frame)) => (
                Some(at.duration_since(start).as_millis() as u64),
                Some(frame),
            ),
            Err(mpsc::TryRecvError::Empty) => (None, None),
            Err(mpsc::TryRecvError::Disconnected) => (None, Some("unavailable".into())),
        }
    }
}

fn poll(previous: &mut HashMap<String, Baseline>) -> Result<String, String> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let list = api::summaries(Some(deadline))?;
    let ids = list
        .iter()
        .filter(|s| matches!(s.state.as_str(), "running" | "paused"))
        .take(MAX_ITEMS)
        .map(|s| s.id.as_str())
        .collect::<Vec<_>>();
    let samples = read(&ids, deadline)?;
    Ok(encode(
        &list,
        samples,
        previous,
        crate::targets::processors(),
    ))
}

// Each field is ASCII and delimiter-free. Even the largest frame fits in a
// single bounded CSV row. Keep labels for display only, never raw API data.
fn encode(
    list: &[api::Summary],
    mut samples: Samples,
    previous: &mut HashMap<String, Baseline>,
    processors: u32,
) -> String {
    let old = std::mem::take(previous);
    let mut items = Vec::new();
    let mut partial = false;
    for s in list {
        if !matches!(s.state.as_str(), "running" | "paused") {
            continue;
        }
        if items.len() == MAX_ITEMS {
            partial = true;
            break;
        }
        if s.id.len() != 64 || !s.id.bytes().all(|b| b.is_ascii_hexdigit()) {
            partial = true;
            continue;
        }
        let id = &s.id[..12];
        let name = s
            .names
            .iter()
            .find_map(|s| {
                s.strip_prefix('/')
                    .filter(|n| n.len() <= 80 && api::safe_label(n))
            })
            .unwrap_or(id);
        let project = s.project().filter(|s| s.len() <= 64).unwrap_or_default();
        let paused = s.state == "paused";
        let mut cpu = String::new();
        let mut ram = String::new();
        if let Some((value, at)) = samples.remove(&s.id) {
            if let Some(bytes) = value.memory_stats.as_ref().and_then(Memory::working_set) {
                ram = (bytes >> 20).to_string();
            }
            if let Some(stats) = value.cpu_stats {
                let now = Baseline {
                    started: s.state.clone(),
                    cpu: stats,
                    at,
                };
                if let Some(pct) = old.get(&s.id).and_then(|last| now.percent(last)) {
                    let host = pct / f64::from(processors);
                    if (0.0..=100.0).contains(&host) {
                        cpu = format!("{host:.2}");
                    }
                }
                previous.insert(s.id.clone(), now);
            }
        }
        items.push(format!(
            "{id}~{name}~{project}~{cpu}~{ram}~{}",
            u8::from(paused)
        ));
    }
    if partial {
        items.push("partial".into());
    }
    if items.is_empty() {
        "empty".into()
    } else {
        items.join("|")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docker::stats::tests::samples;

    fn list(state: &str, name: &str) -> Vec<api::Summary> {
        serde_json::from_value(serde_json::json!([{
            "Id": "a".repeat(64), "State": state, "Names": [name],
            "Labels": { "com.docker.compose.project": "web", "secret": "not-saved" }
        }]))
        .unwrap()
    }

    #[test]
    fn records_host_percent_and_only_known_safe_labels() {
        let mut previous = HashMap::new();
        let rows = list("running", "/api");
        let t = Instant::now();
        let at = |sec| t + Duration::from_secs(sec);
        let mut first = samples(t, 100, 0);
        first
            .values_mut()
            .next()
            .unwrap()
            .0
            .memory_stats
            .as_mut()
            .unwrap()
            .usage = Some(2 << 20);
        assert_eq!(
            encode(&rows, first, &mut previous, 16),
            "aaaaaaaaaaaa~api~web~~1~0"
        );
        assert_eq!(
            encode(&rows, samples(at(2), 900, 150), &mut previous, 16),
            "aaaaaaaaaaaa~api~web~9.38~0~0"
        );
        assert_eq!(
            encode(&rows, Samples::new(), &mut previous, 16),
            "aaaaaaaaaaaa~api~web~~~0"
        );
        assert!(encode(&rows, samples(at(4), 1700, 200), &mut previous, 16).ends_with("~~0~0"));
        let paused = list("paused", "/=bad,cell");
        assert_eq!(
            encode(&paused, samples(at(6), 2500, 200), &mut previous, 16),
            "aaaaaaaaaaaa~aaaaaaaaaaaa~web~~0~1"
        );
        assert_eq!(encode(&[], Samples::new(), &mut previous, 16), "empty");
        assert!(previous.is_empty());
    }

    #[test]
    fn bounds_large_inventories_and_flags_truncation() {
        let rows = (0..257)
            .flat_map(|_| list("running", &format!("/{}", "x".repeat(80))))
            .collect::<Vec<_>>();
        let cell = encode(&rows, Samples::new(), &mut HashMap::new(), 1);
        assert!(cell.ends_with("|partial"));
        assert!(cell.len() < 50_000);
        assert_eq!(cell.split('|').count(), 257);
    }
}
