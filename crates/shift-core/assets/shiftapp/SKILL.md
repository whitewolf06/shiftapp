---
name: shiftapp
description: Coordinate CPU and memory on this PC with ShiftApp MCP before builds, large test runs, Docker builds and container starts. Use across projects. No requests for editing, reading or planning.
---

# ShiftApp

Only for tests explicitly approved by the user for queued execution or an explicitly prioritized build, use the trusted local runner beside the running ShiftApp once. Use `shift-mcp.exe --queue-test [--background] <project> <job> <workers> <peak-MiB> -- <absolute-executable> [args]` or replace `--queue-test [--background]` with `--queue-build`. Enforce worker limits in the command. Never queue a routine defer automatically. Queued jobs use a Windows signal, no request_resources, release_resources or polling. Background mode returns after admission, NOT a test result. Use only for noninteractive tests, report the job ID and check the ShiftApp result. For output or dependent steps wait for the foreground exit code. Restart only on success. For ShiftApp use `scripts/queue-restart.ps1 -Runner <path-to-shift-mcp.exe>`.

Use the local ShiftApp MCP connection on the machine doing the work. Keep this user-level installation across chats and projects. Do not fetch or reinstall it during ordinary runs.

1. Group related work into a bounded job. Estimate peak RAM in MiB for the whole job and the number of concurrent CPU workers. Use a short project slug and a fresh job ID per run. Never include paths, credentials, commands or prompts.
2. Immediately before starting, call `request_resources` once with `project`, `job`, `operation`, `workers`, `ram_mib`, and `adjustable`. Operations: `build`, `test`, `docker_build`, `docker_start`, or `check` for one light check with one worker and at most 1024 MiB. Set adjustable only when the exact worker cap can be enforced. Do not call get_status first. Never poll, including on defer.
3. Only launch on `allow` or `limit`, never above the returned worker count. Use actual runner flags, for example Cargo -j N or Vitest --maxWorkers=N. If limits cannot be applied, release and defer. Avoid nested unbounded parallelism. On `defer` continue lighter work, report what remains untested, and retry once on a new user request, a mode change or another meaningful change of circumstances. Do not claim deferred work passed.
4. In a finally block after the process finishes, call `release_resources` with the same job ID over the same connection, also on failures. Do not release when a command merely yields or starts in the background. Leases expire in 30 minutes. For longer jobs split into stages or renew before expiry with a fresh decision after release. Do not launch a second copy on replay.
5. If the core is unavailable, do not infer permission. Follow the user's offline policy or defer heavy work and report the reason. It cannot resume a finished conversation.

On a build or test grant with a ticket, use the local ShiftApp runner once. In PowerShell, for example, `& $reply.runner --run $reply.ticket '--' cargo.exe test -j $reply.workers`. Use the trusted local shift-mcp.exe from the running ShiftApp build, the executable you already intended to run and explicit arguments. The core never receives commands. Do not echo the ticket, pass it to another client, or bypass a failed launch. Release the reservation even if the runner failed. A managed process and its children can be CPU-capped during overload. A repeated grant marked managed is not a new launch.

Use the guard field in the response to explain overload and any affected groups. For an incident outside a job, call get_status once. No polling.

Only on explicit user request, use keep_awake to control the shared tray timer. Use start with minutes to replace, extend with minutes to add time, until with local HH:MM, indefinite or stop. Read get_status.awake when checking a timer or after a lost response. Never repeat an extension blindly. Do not promise protection against manual sleep, shutdown or network failures.
