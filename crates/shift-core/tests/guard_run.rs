use serde_json::json;
use shift_core::agents::{Budget, Command, Job, Load, Operation, Packet, channel};
use std::{
    fs,
    os::windows::io::{FromRawHandle, OwnedHandle},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::System::{JobObjects::*, SystemServices::JOB_OBJECT_QUERY},
    core::HSTRING,
};

fn query(id: &str) -> (u32, u32) {
    let name = HSTRING::from(format!(r"Local\ShiftApp-Run-{id}"));
    let mut cpu = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION::default();
    let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
    // SAFETY: read-only access to the job created by this test. Both buffers
    // have the requested size and the handle is closed at the end of the scope.
    unsafe {
        let job = OpenJobObjectW(JOB_OBJECT_QUERY, false, &name).unwrap();
        let _owner = OwnedHandle::from_raw_handle(job.0);
        QueryInformationJobObject(
            Some(job),
            JobObjectBasicAccountingInformation,
            (&raw mut info).cast(),
            size_of_val(&info) as u32,
            None,
        )
        .unwrap();
        QueryInformationJobObject(
            Some(job),
            JobObjectCpuRateControlInformation,
            (&raw mut cpu).cast(),
            size_of_val(&cpu) as u32,
            None,
        )
        .unwrap();
        let rate = if cpu.ControlFlags.0 == 0 {
            0
        } else {
            assert_eq!(
                cpu.ControlFlags,
                JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP
            );
            cpu.Anonymous.CpuRate
        };
        (info.ActiveProcesses, rate)
    }
}

#[test]
#[ignore = "invoked inside the isolated runner only"]
fn guard_child() {
    let Some(dir) = std::env::var_os("SHIFTAPP_GUARD_STUB") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    assert_eq!(std::env::var("CARGO_BUILD_JOBS").unwrap(), "2");
    assert_eq!(std::env::var("RAYON_NUM_THREADS").unwrap(), "1");
    fs::write(dir.join("ready"), []).unwrap();
    let end = Instant::now() + Duration::from_secs(12);
    while Instant::now() < end {
        if dir.join("finish").exists() {
            std::process::exit(37);
        }
        thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn real_runner_limits_only_its_group_restores_and_forwards_exit_code() {
    let dir = std::env::temp_dir().join(format!("shift-guard-{}", channel::identifier().unwrap()));
    fs::create_dir(&dir).unwrap();
    let mut budget = Budget::default();
    let mut request = Packet {
        owner: "session".into(),
        agent: "tester".into(),
        command: Command::Request {
            task: Job {
                job: "test".into(),
                project: "stub".into(),
                operation: Operation::Test,
                workers: 2,
                ram_mib: 512,
                adjustable: true,
            },
        },
    };
    let answer = budget
        .handle(
            &request,
            Some(Load {
                cores: 8,
                cpu_percent: 15,
                free_mib: 8192,
            }),
            Instant::now(),
        )
        .unwrap();
    let ticket = answer["ticket"].as_str().unwrap();
    assert_eq!(budget.rows(Instant::now())[0]["managed"], false);
    let budget = Arc::new(Mutex::new(budget));
    let shared = budget.clone();
    let (tx, rx) = mpsc::channel();
    let server = channel::Server::start(&dir, move |packet| {
        let result = shared
            .lock()
            .unwrap()
            .handle(&packet, None, Instant::now())
            .unwrap_or_else(|error| json!({"error":error}));
        if let Some(id) = result["group"].as_str() {
            tx.send(id.to_owned()).unwrap();
        }
        result
    })
    .unwrap();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_shift-mcp"))
        .arg("--test-dir")
        .arg(&dir)
        .args(["--run", ticket, "--"])
        .arg(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "guard_child", "--nocapture"])
        .env("SHIFTAPP_GUARD_STUB", &dir)
        .env("CARGO_BUILD_JOBS", "5")
        .env("RAYON_NUM_THREADS", "1")
        .spawn()
        .unwrap();
    let id = rx.recv_timeout(Duration::from_secs(6)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(6);
    while !dir.join("ready").exists() {
        assert_eq!(child.try_wait().unwrap(), None);
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(20));
    }
    {
        let mut b = budget.lock().unwrap();
        assert_eq!(query(&id), (2, 0));
        assert_eq!(b.rows(Instant::now())[0]["managed"], true);
        assert_eq!(b.watch(), (0, 0));
        assert_eq!(query(&id), (2, 0));
        assert_eq!(b.mitigate(true, true), (1, 0));
        assert_eq!(query(&id), (2, 1000));
        assert_eq!(b.protect(true), (1, 0));
        assert_eq!(query(&id), (2, 500));
        assert_eq!(b.rows(Instant::now())[0]["limited"], true);
        assert_eq!(b.protect(false), (0, 0));
        assert_eq!(query(&id), (2, 0));
        // Work admitted this task. It must still be protected after entering Game.
        b.game = true;
        assert_eq!(b.protect(true), (1, 0));
        assert_eq!(query(&id), (2, 500));
        request.command = Command::Release { job: "test".into() };
        let released = b.handle(&request, None, Instant::now()).unwrap();
        assert_eq!(released["released"], true);
        assert_eq!(released["lowest_cpu_cap_percent"], 5.);
        assert_eq!(query(&id), (2, 0));
    }
    fs::write(dir.join("finish"), []).unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(37));
    drop(server);
    fs::remove_dir_all(dir).unwrap();
}
