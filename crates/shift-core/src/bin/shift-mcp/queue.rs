//! A local runner waits on a Windows event. No command enters the MCP server.
use crate::run::{check_reply, launch_reply};
use serde_json::Value;
use shift_core::agents::{
    Command, Job, Operation, Packet, channel,
    queue_signal::{ProcessWatch, Signal},
};
use std::{ffi::OsString, io, path::Path};

fn number(arg: &OsString) -> io::Result<u32> {
    arg.to_str()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| io::Error::other("expected a positive numeric estimate"))
}

pub fn launch(dir: &Path, args: Vec<OsString>) -> io::Result<i32> {
    let [project, job, workers, ram, separator, executable, rest @ ..] = args.as_slice() else {
        return Err(io::Error::other(
            "Usage: --queue-build <project> <job> <workers> <ram-mib> -- <absolute-executable> [args]",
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
        operation: Operation::Build,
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
    let submitted = call(Command::QueueBuild {
        task,
        pid: std::process::id(),
    })?;
    check_reply(&submitted)?;
    let pid = submitted["core"]
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| io::Error::other("missing ShiftApp process"))?;
    let core = ProcessWatch::open(pid)?;
    eprintln!("Priority build queued in ShiftApp.");
    loop {
        signal.wait(&core)?;
        let reply = call(Command::ClaimBuild)?;
        if reply["error"] == "cancelled" {
            eprintln!("Priority build cancelled in ShiftApp.");
            return Ok(130);
        }
        check_reply(&reply)?;
        if reply["wait"] == true {
            continue;
        }
        let outcome = launch_reply(&reply, executable, rest);
        let success = matches!(outcome, Ok(0));
        let finish = call(Command::FinishBuild { success });
        let exit = outcome?;
        check_reply(&finish?)?;
        return Ok(exit);
    }
}
