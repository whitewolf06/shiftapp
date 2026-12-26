//! Local MCP stdio adapter. Only JSON-RPC is written to stdout.
mod protocol;
mod queue;
mod run;
mod skill;
use serde_json::json;
use shift_core::agents::channel;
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
    let mut queued = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--run" | "--queue-build") if !ensure => {
                queued = arg == "--queue-build";
                launch = Some(args.by_ref().collect::<Vec<_>>());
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
    if let Some(args) = launch {
        let result = if queued {
            queue::launch(&dir, args)?
        } else {
            run::launch(&dir, args)?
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
