//! Local MCP stdio adapter. Only JSON-RPC is written to stdout.
mod protocol;
mod queue;
mod run;
mod skill;
use serde_json::json;
use shift_core::agents::{Operation, channel};
use std::{
    env,
    io::{self, BufRead, Read, Write},
    path::PathBuf,
};

fn main() -> io::Result<()> {
    let mut test = None;
    let mut ensure = false;
    let mut only = false;
    let mut args = env::args_os().skip(1);
    let mut launch = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--run" | "--queue-build" | "--queue-test" | "--queue-test-worker") if !ensure => {
                let params = args.by_ref().collect::<Vec<_>>();
                if arg == "--queue-test" && params.first().is_some_and(|p| p == "--background") {
                    return queue::submit(test.as_deref(), &params[1..]);
                }
                launch = Some((arg, params));
                break;
            }
            Some("--ensure-skill") => ensure = true,
            Some("--install-skill") => {
                ensure = true;
                only = true
            }
            Some("--test-dir") if test.is_none() => {
                test = Some(
                    args.next()
                        .map(PathBuf::from)
                        .filter(|p| p.is_absolute())
                        .ok_or_else(|| io::Error::other("expected an absolute test directory"))?,
                )
            }
            _ => return Err(io::Error::other("unsupported option")),
        }
    }
    if ensure {
        let home = test
            .as_ref()
            .map(|d| d.join("test-home"))
            .or_else(|| env::var_os("USERPROFILE").map(PathBuf::from))
            .filter(|p| p.is_absolute())
            .ok_or_else(|| io::Error::other("no user folder"))?;
        match skill::install(&home) {
            Ok(created) if only => {
                eprintln!(
                    "{}",
                    if created {
                        "Installed shiftapp"
                    } else {
                        "Existing skill preserved"
                    }
                );
                return Ok(());
            }
            Err(e) if only => return Err(e),
            Err(e) => eprintln!("Skill installation skipped: {e}"),
            _ => {}
        }
    }
    let dir = test
        .or_else(|| env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("ShiftApp")))
        .ok_or_else(|| io::Error::other("no data directory"))?;
    if let Some((arg, args)) = launch {
        let result = match arg.to_str() {
            Some("--run") => run::launch(&dir, args)?,
            Some("--queue-build") => queue::launch(&dir, args, Operation::Build, false)?,
            _ => queue::launch(&dir, args, Operation::Test, arg == "--queue-test-worker")?,
        };
        std::process::exit(result);
    }
    let mut session = protocol::Session::new(channel::identifier()?, dir);
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        if input.by_ref().take(65537).read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if line.len() > 65536 {
            if !line.ends_with(b"\n") {
                input.skip_until(b'\n')?;
            }
            writeln!(
                output,
                "{}",
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Request too large"}})
            )?;
        } else if let Some(reply) = session.reply(&line) {
            serde_json::to_writer(&mut output, &reply)?;
            writeln!(output)?;
        }
        output.flush()?;
    }
    Ok(())
}
