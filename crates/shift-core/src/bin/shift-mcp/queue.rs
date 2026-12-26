//! A local runner waits on a Windows event. No command enters the MCP server.
use crate::run::{check_reply, launch_reply};
use serde_json::Value;
use shift_core::agents::{
    Command, Job, Operation, Packet, channel,
    queue_signal::{ProcessWatch, Signal},
};
use std::{
    ffi::OsString,
    io::{self, BufRead, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::Stdio,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

// A private pipe acknowledges admission, never completion. The caller can leave
// after the ACK. The worker owns the signal and the command for the whole wait.
pub fn submit(test_dir: Option<&Path>, args: &[OsString]) -> io::Result<()> {
    let mut worker = std::process::Command::new(std::env::current_exe()?);
    if let Some(dir) = test_dir {
        worker.arg("--test-dir").arg(dir);
    }
    let mut child = worker
        .arg("--queue-test-worker")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut receipt = String::new();
    let pipe = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("missing receipt pipe"))?;
    io::BufReader::new(pipe).read_line(&mut receipt)?;
    if receipt.trim() != "queued" {
        let _ = child.wait();
        return Err(io::Error::other(
            "ShiftApp did not confirm the test submission",
        ));
    }
    println!("Queued in ShiftApp. Check the panel for the test result.");
    Ok(())
}

fn number(arg: &OsString) -> io::Result<u32> {
    arg.to_str()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| io::Error::other("expected a positive numeric estimate"))
}

pub fn launch(
    dir: &Path,
    args: Vec<OsString>,
    operation: Operation,
    background: bool,
) -> io::Result<i32> {
    let [project, job, workers, ram, separator, executable, rest @ ..] = args.as_slice() else {
        return Err(io::Error::other(
            "Usage: --queue-build|--queue-test <project> <job> <workers> <ram-mib> -- <absolute-executable> [args]",
        ));
    };
    if separator != "--" || !Path::new(executable).is_absolute() || !Path::new(executable).is_file()
    {
        return Err(io::Error::other(
            "expected -- and an existing absolute executable path",
        ));
    }
    let task = Job {
        project: project.to_str().unwrap_or("").into(),
        job: job.to_str().unwrap_or("").into(),
        operation,
        workers: number(workers)?,
        ram_mib: number(ram)?,
        adjustable: false,
    };
    let (owner, signal) = Signal::create()?;
    let call = |command| -> io::Result<Value> {
        channel::call(
            dir,
            &Packet {
                owner: owner.clone(),
                agent: "priority-runner".into(),
                command,
            },
        )
    };
    let submitted = call(Command::Enqueue {
        task,
        pid: std::process::id(),
    })?;
    check_reply(&submitted)?;
    let pid = submitted["core"]
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| io::Error::other("missing ShiftApp process"))?;
    let core = ProcessWatch::open(pid)?;
    if background {
        let mut pipe = io::stdout().lock();
        writeln!(pipe, "queued")?;
        pipe.flush()?;
    } else {
        eprintln!("Priority job queued in ShiftApp.");
    }
    loop {
        signal.wait(&core)?;
        let reply = call(Command::Claim)?;
        if reply["error"] == "cancelled" {
            eprintln!("Priority job cancelled in ShiftApp.");
            return Ok(130);
        }
        check_reply(&reply)?;
        if reply["wait"] == true {
            continue;
        }
        let outcome = launch_reply(&reply, executable, rest, background);
        let success = matches!(outcome, Ok(0));
        let finish = call(Command::Finish { success });
        let exit = outcome?;
        check_reply(&finish?)?;
        return Ok(exit);
    }
}
