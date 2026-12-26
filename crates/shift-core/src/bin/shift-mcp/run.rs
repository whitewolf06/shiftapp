//! Explicit local command only. No executable or arguments cross MCP or the pipe.
use serde_json::Value;
use shift_core::agents::{Command, Packet, channel, managed::Runner};
use std::{ffi::OsString, io, os::windows::process::CommandExt, path::Path, process::Stdio};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

pub fn launch(dir: &Path, args: Vec<OsString>) -> io::Result<i32> {
    let [key, separator, program, rest @ ..] = args.as_slice() else {
        return Err(io::Error::other(
            "Usage: --run <ticket> -- <executable> [args]",
        ));
    };
    let ticket = key.to_str().unwrap_or("");
    if separator != "--"
        || program.is_empty()
        || ticket.len() != 32
        || !ticket.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(io::Error::other("invalid launch arguments"));
    }
    let packet = Packet {
        owner: channel::identifier()?,
        agent: "shift-run".into(),
        command: Command::Bind {
            ticket: ticket.to_owned(),
        },
    };
    launch_reply(&channel::call(dir, &packet)?, program, rest, false)
}

pub(super) fn check_reply(result: &Value) -> io::Result<()> {
    if let Some(reason) = result["error"].as_str() {
        return Err(io::Error::other(format!(
            "ShiftApp refused this launch: {reason}"
        )));
    }
    Ok(())
}

pub(super) fn launch_reply(
    result: &Value,
    program: &OsString,
    rest: &[OsString],
    background: bool,
) -> io::Result<i32> {
    check_reply(result)?;
    let core = result["core"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| io::Error::other("missing core"))?;
    let group = result["group"]
        .as_str()
        .ok_or_else(|| io::Error::other("missing group"))?;
    let runner = Runner::join(group, core)?;
    let workers = result["workers"]
        .as_u64()
        .filter(|n| (1..=256).contains(n))
        .ok_or_else(|| io::Error::other("invalid workers"))?;
    let mut child = std::process::Command::new(program);
    if background {
        child
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    }
    // Preserve stricter user limits. The agent must still pass explicit flags
    // for its runner, as these tools can override environment defaults.
    for var in [
        "CARGO_BUILD_JOBS",
        "RUST_TEST_THREADS",
        "RAYON_NUM_THREADS",
        "GOMAXPROCS",
    ] {
        let n = std::env::var(var)
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|n| *n > 0)
            .unwrap_or(workers);
        child.env(var, n.min(workers).to_string());
    }
    runner.wait(child.args(rest).spawn()?)
}
