use super::*;
use std::{sync::Mutex, time::Duration};

struct LocalJob(Child);

impl LocalJob {
    fn start(dir: &Path, name: &str, flags: &[&str]) -> Self {
        let runner = env!("CARGO_BIN_EXE_shift-mcp");
        Self(
            Command::new(runner)
                .arg("--test-dir")
                .arg(dir)
                .args(flags)
                .args(["fixture", name, "1", "256", "--", runner, "--test-dir"])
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
        panic!("the event never woke the local runner");
    }
}
impl Drop for LocalJob {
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
    panic!("local runner did not submit");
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
    let mut runner = LocalJob::start(&dir, "success", &["--queue-build"]);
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
    let mut cancelled = LocalJob::start(&dir, "cancelled", &["--queue-test"]);
    wait_for_queue(&budget, 2);
    {
        let mut budget = budget.lock().unwrap();
        let rows = budget.priority_rows();
        assert_eq!(rows[0]["operation"], "test");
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

#[test]
fn priority_background_test_acknowledges_then_waits_for_signal_and_reports_once() {
    let dir = std::env::temp_dir().join(channel::identifier().unwrap());
    fs::create_dir(&dir).unwrap();
    let mut state = Budget::default();
    let (send, results) = std::sync::mpsc::channel();
    state.on_queue_result(move || send.send(()).unwrap());
    let budget = Arc::new(Mutex::new(state));
    let calls = Arc::new(AtomicUsize::new(0));
    let (b, c) = (budget.clone(), calls.clone());
    let _server = channel::Server::start(&dir, move |packet| {
        c.fetch_add(1, SeqCst);
        b.lock()
            .unwrap()
            .handle(&packet, None, Instant::now())
            .unwrap_or_else(|error| json!({"error":error}))
    })
    .unwrap();
    let flags = ["--queue-test", "--background"];
    let marker = dir.join("test-home/.agents/skills/shiftapp/SKILL.md");
    assert_eq!(LocalJob::start(&dir, "background", &flags).exit_code(), 0);
    thread::sleep(Duration::from_millis(250));
    assert_eq!(calls.load(SeqCst), 1);
    assert!(!marker.exists());
    assert_eq!(
        budget.lock().unwrap().priority_rows()[0]["phase"],
        "waiting"
    );
    assert_ne!(LocalJob::start(&dir, "background", &flags).exit_code(), 0);
    assert_eq!(budget.lock().unwrap().priority_rows().len(), 1);
    budget.lock().unwrap().tick_priority(
        Some(Load {
            cpu_percent: 10,
            free_mib: 8192,
            cores: 8,
        }),
        Instant::now(),
    );
    results.recv_timeout(Duration::from_secs(6)).unwrap();
    let mut state = budget.lock().unwrap();
    assert_eq!(calls.load(SeqCst), 4); // enqueue, duplicate rejected, claim, finish
    assert!(marker.is_file());
    assert_eq!(state.priority_rows()[0]["phase"], "done");
    assert!(state.rows(Instant::now()).is_empty());
    assert_eq!(
        state.take_queue_result().unwrap(),
        "Тесты · fixture · background\nУспешно"
    );
    assert!(state.take_queue_result().is_none());
}
