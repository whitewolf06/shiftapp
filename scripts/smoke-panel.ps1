#requires -Version 7.0
[CmdletBinding()]
param(
    [switch]$WithShift,
    [switch]$DockerStats,
    [switch]$CompileOnly,
    [string]$Exe = (Join-Path $PSScriptRoot '../target/release/shift-core.exe')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'Panel IPC needs Windows.' }
$root = Split-Path -Parent $PSScriptRoot
$folder = Join-Path $root ('target/panel-smoke/' + [Guid]::NewGuid().ToString('N'))
$state = Join-Path $folder 'state'
$project = Join-Path $state 'fixture'
$null = [IO.Directory]::CreateDirectory($state)
$deps = Join-Path $root 'target/release/deps'
$library = Get-ChildItem -LiteralPath $deps -Filter 'libserde_json-*.rlib' |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (!$library) { throw 'Build shift-core in release mode before compiling the test client.' }

# The production core launches this disposable protocol peer from its own isolated directory.
# Only the test Node may change priority. The optional Docker probe reads counters
# without sending any choice or persisting the user's inventory.
$source = @'
#![windows_subsystem = "windows"]
use serde_json::{Value, json};
use std::{env, fs, io::{self, Write}, path::Path, thread, time::Duration};

fn request(id: u64, command: Value) -> Value {
    let mut out = io::stdout().lock();
    writeln!(out, "{}", json!({"v":1, "id":id, "request":command})).unwrap();
    out.flush().unwrap();
    let mut line = String::new();
    assert!(io::stdin().read_line(&mut line).unwrap() > 0);
    let reply: Value = serde_json::from_str(&line).unwrap();
    assert!(reply["v"] == 1 && reply["id"] == id);
    reply
}

fn checkpoint(dir: &Path, step: &str) {
    fs::write(dir.join(step), b"ready").unwrap();
    for _ in 0..1500 {
        if dir.join(format!("{step}.ack")).exists() { return }
        if dir.join("cancel").exists() { std::process::exit(1) }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("Missing acknowledgement");
}

fn main() {
    if env::var("SHIFTAPP_PANEL_TEST").as_deref() != Ok("1") { std::process::exit(1) }
    let dir = std::path::PathBuf::from(env::var_os("SHIFTAPP_PANEL_DIR").unwrap());
    let failed = dir.join("failed");
    std::panic::set_hook(Box::new(move |info| {
        let line = info.location().map_or(0, |p| p.line());
        let _ = fs::write(&failed, format!("IPC test failed at client line {line}"));
    }));
    let fixture: Value = serde_json::from_slice(&fs::read(dir.join("fixture.json")).unwrap()).unwrap();
    let id = json!({"pid":fixture["pid"], "creation":fixture["creation"]});
    let start = request(1, json!({"kind":"status"}));
    assert!(start["data"]["page"] == "projects" && start["data"]["members"] == json!([]));
    assert!(start["data"]["active"] == false && start["data"]["busy"] == false);
    assert!(start["data"]["version"].as_str().is_some_and(|v| !v.is_empty()));
    let inventory = request(2, json!({"kind":"projects"}));
    let root = dir.join("fixture");
    let row = inventory["data"].as_array().unwrap().iter().find(|r|
        r["root"].as_str().is_some_and(|path| path.eq_ignore_ascii_case(root.to_str().unwrap()))
    ).unwrap();
    let members = row["members"].as_array().unwrap();
    assert!(members.len() == 1);
    let node = &members[0];
    assert!(node["pid"] == id["pid"] && node["creation"] == id["creation"] && node["eligible"] == true);
    assert!(node["name"].as_str().unwrap().eq_ignore_ascii_case("node.exe"));
    assert!(node["ports"].as_array().unwrap().contains(&fixture["port"]));
    assert!(node["working_set"].as_u64().unwrap() > 0 && node["private_bytes"].as_u64().unwrap() > 0);
    let stale = json!({"pid":id["pid"], "creation":"1"});
    assert!(request(3, json!({"kind":"choose","members":[stale]}))["error"].is_string());
    assert!(request(22,json!({"kind":"choose","members":[id],"watch":["unknown"]}))["error"].is_string());
    let selection = request(4, json!({"kind":"choose","members":[id],"watch":[row["root"]]}));
    assert_eq!(selection["data"]["watch"],json!([row["root"]]));
    assert_eq!(selection["data"]["automatic"],0);
    assert!(selection["data"]["members"] == json!([id]) && selection["data"]["active"] == false);
    checkpoint(&dir, "selected");
    let diagnostic = request(10, json!({"kind":"status"}));
    assert_eq!(diagnostic["data"]["diagnostics"]["recording"], false);
    assert_eq!(diagnostic["data"]["diagnostics"]["auto"], false);
    assert_eq!(request(11, json!({"kind":"autoenable"}))["data"]["diagnostics"]["auto"], true);
    let game = request(5, json!({"kind":"game"}));
    assert_eq!(game["data"]["diagnostics"]["automatic"], true);
    let mut sampled = false;
    for i in 0..100 {
        let state = request(100+i, json!({"kind":"status"}));
        let d = &state["data"]["diagnostics"];
        assert!(d["error"].is_null(), "{d}");
        if d["latest"]["group_cpu_pct"].is_number() {
            assert_eq!(d["latest"]["group_alive"],1);
            assert!(d["latest"]["ram_available_mib"].is_number());
            assert!(d["bytes"].as_u64().unwrap()>0);
            sampled = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    assert!(sampled);
    assert_eq!(game["data"]["report"][0]["ok"],true);
    assert!(request(501,json!({"kind":"mark"}))["error"].is_null());
    let history=request(502,json!({"kind":"history","file":null,"at":null}));
    assert_eq!(history["data"]["marks"].as_array().unwrap().len(),1);
    assert!(history["data"]["rows"].as_array().unwrap().iter().any(|r|r["mark"]=="1" && r["game"]=="1"));
    assert!(request(503,json!({"kind":"startup","on":true}))["error"].is_string());
    assert!(game["data"]["active"] == true && game["data"]["pending_count"] == 1);
    assert!(request(6, json!({"kind":"choose","members":[]}))["error"].is_string());
    checkpoint(&dir, "game");
    let work = request(7, json!({"kind":"work"}));
    assert_eq!(work["data"]["diagnostics"]["recording"],false);
    assert_eq!(work["data"]["report"][0]["ok"],true);
    assert!(request(504,json!({"kind":"mark"}))["error"].is_string());
    assert_eq!(request(12,json!({"kind":"autodisable"}))["data"]["diagnostics"]["auto"],false);
    assert_eq!(request(13,json!({"kind":"record"}))["data"]["diagnostics"]["recording"],true);
    assert_eq!(request(14,json!({"kind":"stoprecord"}))["data"]["diagnostics"]["recording"],false);
    assert!(work["data"]["active"] == false && work["data"]["members"] == json!([id]));
    let clear = request(8, json!({"kind":"choose","members":[]}));
    assert!(clear["data"]["members"] == json!([]) && clear["data"]["pending_count"] == 0);
    assert!(request(15, json!({"kind":"containerstats"}))["error"].is_string());
    if fixture["docker_stats"] == true {
        let inventory = request(16, json!({"kind":"containers"}));
        let rows = inventory["data"].as_array().unwrap();
        checkpoint(&dir, "counters");
        let mut measured = false;
        for index in 0..4 {
            let start = std::time::Instant::now();
            let frame = request(17 + index, json!({"kind":"containerstats"}));
            let data = &frame["data"];
            assert!(data["processors"].as_u64().is_some_and(|n| n > 0));
            let items = data["items"].as_array().unwrap();
            assert!(items.len() == rows.len());
            for (item, row) in items.iter().zip(rows) {
                assert!(item["id"] == row["id"] && item["started"] == row["started"]);
                assert!(index > 0 || item["cpu"].is_null());
                measured |= item["cpu"].is_number() && item["ram"].is_number();
            }
            if index < 3 {
                thread::sleep(Duration::from_secs(2).saturating_sub(start.elapsed()));
            }
        }
        assert!(rows.is_empty() || measured);
        let state = request(21, json!({"kind":"status"}));
        assert_eq!(state["data"]["docker"],json!({"items":[], "pending":0}));
    }
    checkpoint(&dir, "navigate");
    let mut open = false;
    for i in 0..60 {
        let status = request(300+i,json!({"kind":"status"}));
        if status["data"]["page"] == "servers" && status["data"]["navigation"] == 2 {
            open = true;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(open);
    let scan = request(23,json!({"kind":"servers"}));
    assert_eq!(scan["data"]["read_only"],true);
    assert!(scan["data"]["items"].as_array().unwrap().iter().all(|s| s["creation"].is_string()));
    assert!(request(24, json!({"kind":"confirmserver","scan":scan["data"]["scan"],
        "pid":id["pid"],"creation":id["creation"]}))["error"].is_string());
    fs::write(dir.join("done"), b"ok").unwrap();
}
'@
$peer = Join-Path $folder 'shift-ui.exe'
$source | & rustc - --edition 2024 --crate-name panel_fixture -C lto=thin -C opt-level=1 -C strip=symbols -L "dependency=$deps" --extern "serde_json=$($library.FullName)" -o $peer
if ($LASTEXITCODE) { throw 'Failed to build the IPC test client.' }
if ($CompileOnly) { return $peer }

if (!('ShiftPanelSmoke.Window' -as [type])) {
    Add-Type -Namespace ShiftPanelSmoke -Name Window -MemberDefinition @'
        [System.Runtime.InteropServices.DllImport("user32.dll")]
        public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint owner);
        [System.Runtime.InteropServices.DllImport("user32.dll", ExactSpelling=true)]
        public static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp);
'@
}

function Send-CoreMessage([uint32]$Message, [int]$Command) {
    $owner = 0U
    if ($core.HasExited -or ![ShiftPanelSmoke.Window]::GetWindowThreadProcessId($window, [ref]$owner) -or
        $owner -ne $core.Id -or ![ShiftPanelSmoke.Window]::PostMessageW($window,$Message,[IntPtr]$Command,[IntPtr]::Zero)) {
        throw 'Unexpected test window or failed message.'
    }
}

function Wait-TestFile([string]$Name) {
    $path = Join-Path $state $Name
    $failure = Join-Path $state 'failed'
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.ElapsedMilliseconds -lt 20000) {
        if ($child.HasExited) { throw 'Fixture exited unexpectedly.' }
        if ($null -ne $core -and $core.HasExited) { throw 'Test core exited unexpectedly.' }
        try {
            if ([IO.File]::Exists($failure)) { throw [IO.File]::ReadAllText($failure) }
            if ([IO.File]::Exists($path)) {
                $text = [IO.File]::ReadAllText($path)
                if ($text) { return $text }
            }
        } catch [IO.IOException] {
            if (($_.Exception.GetBaseException().HResult -band 0xffff) -notin 2, 32, 33) { throw }
        }
        [Threading.Thread]::Sleep(10)
    }
    throw "Timeout waiting for $Name."
}

$copy = Join-Path $folder 'shift-core.exe'
[IO.File]::Copy((Resolve-Path -LiteralPath $Exe).ProviderPath, $copy, $false)
$null = [IO.Directory]::CreateDirectory((Join-Path $project '.git'))
$info = [Diagnostics.ProcessStartInfo]::new((Get-Command node.exe -CommandType Application | Select-Object -First 1).Source)
$info.UseShellExecute = $false
$info.CreateNoWindow = $true
$info.WorkingDirectory = $project
$null = $info.Environment.Remove('NODE_OPTIONS')
$null = $info.Environment.Remove('NODE_PATH')
$info.ArgumentList.Add('-e')
$info.ArgumentList.Add(@'
const fs = require('node:fs')
const server = require('node:net').createServer()
server.listen(0, '127.0.0.1', () => {
  fs.writeFileSync('started.tmp', String(server.address().port))
  fs.renameSync('started.tmp', 'started')
})
setTimeout(() => process.exit(0), 120000)
'@)
$child = $core = $null
$window = [IntPtr]::Zero
try {
    $child = [Diagnostics.Process]::Start($info)
    $null = $child.SafeHandle
    $child.PriorityClass = 'Normal'
    $port = [int](Wait-TestFile 'fixture/started')
    $fixture = @{ pid=$child.Id; creation=$child.StartTime.ToFileTimeUtc().ToString(); port=$port; docker_stats=$DockerStats.IsPresent }
    $fixture | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $state 'fixture.json') -Encoding utf8
    $arguments = @('--test-dir', ('"' + $state + '"'))
    if ($WithShift) { $arguments += '--test-shift' }
    $core = Start-Process -FilePath $copy -ArgumentList $arguments -WorkingDirectory $state -WindowStyle Hidden -PassThru
    $null = $core.SafeHandle
    $ready = Wait-TestFile 'ready.json' | ConvertFrom-Json
    if ($ready.pid -ne $core.Id -or $ready.mode -ne 'work' -or $null -ne $ready.target_pid -or $ready.error) {
        throw 'Unexpected initial core state.'
    }
    $window = [IntPtr][long]$ready.hwnd
    if (!$ready.tray -or $ready.keys.Count -ne 3 -or $ready.keys -contains $false) {
        throw 'Missing tray or hotkeys. Try -WithShift.'
    }
    Send-CoreMessage 0x111 111
    $steps = @('selected','game')
    if ($DockerStats) { $steps += 'counters' }
    foreach ($step in ($steps + 'navigate' + 'done')) {
        $null = Wait-TestFile $step
        $expected = if ($step -eq 'game') { 'BelowNormal' } else { 'Normal' }
        $child.Refresh()
        if ($child.HasExited -or $child.PriorityClass -ne $expected) { throw "Wrong priority at $step." }
        if ($step -eq 'counters') {
            $timer = [Diagnostics.Stopwatch]::StartNew()
            $t0 = $core.TotalProcessorTime.TotalMilliseconds
        }
        if ($step -eq 'navigate') { Send-CoreMessage 0x111 108 }
        if ($step -ne 'done') { [IO.File]::WriteAllText((Join-Path $state "$step.ack"),'ok') }
    }
    if ($DockerStats) {
        $core.Refresh()
        $cpu = 100 * ($core.TotalProcessorTime.TotalMilliseconds - $t0) / $timer.Elapsed.TotalMilliseconds / [Environment]::ProcessorCount
        $ws = $core.WorkingSet64 / 1MB
    }
    Send-CoreMessage 0x10 0
    if (!$core.WaitForExit(5000) -or $core.ExitCode -ne 0) { throw 'Core failed to close.' }
    if (Test-Path -LiteralPath (Join-Path $state 'recovery.json')) { throw 'Journal left behind.' }
    $report = [ordered]@{
        result = 'pass'
        sha256 = (Get-FileHash -LiteralPath $copy).Hash
        test_dir = $state
        fixture_pid = $child.Id
        priority = 'Normal -> BelowNormal -> Normal'
        verified = 'projects, PID and creation, port, memory, stale identity, watch, game, locked group, work, clear, tray navigation, read-only servers'
    }
    if ($DockerStats) {
        $report.docker = @{ frames=4; core_cpu_percent=[Math]::Round($cpu,3); core_final_ws_mib=[Math]::Round($ws,2) }
    }
    $json = $report | ConvertTo-Json
    $json | Set-Content -LiteralPath (Join-Path $folder 'summary.json') -Encoding utf8
    Write-Output $json
} finally {
    try {
        if ($null -ne $core -and !$core.HasExited) {
            [IO.File]::WriteAllText((Join-Path $state 'cancel'), 'stop')
            if ($window -ne [IntPtr]::Zero) { Send-CoreMessage 0x10 0 }
            $null = $core.WaitForExit(5000)
        }
    } finally {
        foreach ($owned in $core,$child) {
            if ($null -eq $owned) { continue }
            try {
                if (!$owned.HasExited) { $owned.Kill(); $null = $owned.WaitForExit(5000) }
            } finally { $owned.Dispose() }
        }
    }
}
