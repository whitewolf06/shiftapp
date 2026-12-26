use super::*;
use std::{sync::Mutex, time::Duration};

struct LocalBuild(Child);

impl LocalBuild {
    fn start(dir: &Path, name: &str) -> Self {
        let runner = env!("CARGO_BIN_EXE_shift-mcp");
        Self(
            Command::new(runner)
                .arg("--test-dir")
                .arg(dir)
                .args([
                    "--queue-build",
                    "fixture",
                    name,
                    "1",
                    "256",
                    "--",
                    runner,
                    "--test-dir",
                ])
                .arg(dir)
                .arg("--install-skill")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        )
    }

    fn exit_code(&mut self) -> i32 {
        for _ in 0..200 {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status.code().unwrap();
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("the event never woke the local build");
    }
}
impl Drop for LocalBuild {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn wait_for_queue(budget: &Mutex<Budget>, count: usize) {
    for _ in 0..200 {
        if budget.lock().unwrap().priority_rows().len() == count {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("local build did not submit");
}

#[test]
fn priority_runner_waits_for_the_core_signal_and_cancellation() {
    let dir = std::env::temp_dir().join(channel::identifier().unwrap());
    fs::create_dir(&dir).unwrap();
    let budget = Arc::new(Mutex::new(Budget::default()));
    let server_budget = budget.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let server_calls = calls.clone();
    let server = channel::Server::start(&dir, move |packet| {
        server_calls.fetch_add(1, SeqCst);
        server_budget
            .lock()
            .unwrap()
            .handle(&packet, None, Instant::now())
            .unwrap_or_else(|error| json!({"error":error}))
    })
    .unwrap();
    let mut runner = LocalBuild::start(&dir, "success");
    wait_for_queue(&budget, 1);
    let marker = dir.join("test-home/.agents/skills/shiftapp/SKILL.md");
    thread::sleep(Duration::from_millis(250));
    assert_eq!(calls.load(SeqCst), 1);
    assert!(!marker.exists());
    budget.lock().unwrap().tick_priority(
        Some(Load {
            cpu_percent: 10,
            free_mib: 8192,
            cores: 8,
        }),
        Instant::now(),
    );
    assert_eq!(runner.exit_code(), 0);
    assert!(marker.is_file());
    assert_eq!(calls.load(SeqCst), 3);
    assert_eq!(budget.lock().unwrap().priority_rows()[0]["phase"], "done");

    fs::remove_file(&marker).unwrap();
    let mut cancelled = LocalBuild::start(&dir, "cancelled");
    wait_for_queue(&budget, 2);
    {
        let mut budget = budget.lock().unwrap();
        let rows = budget.priority_rows();
        assert!(budget.cancel_priority(rows[0]["id"].as_str().unwrap()));
    }
    assert_eq!(cancelled.exit_code(), 130);
    assert!(!marker.exists());
    assert_eq!(
        budget.lock().unwrap().priority_rows()[0]["phase"],
        "cancelled"
    );
    drop(server);
}
