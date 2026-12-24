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
# Only the test Node and fixture app may change priority. The optional Docker probe reads counters
# without sending any choice or persisting the user's inventory.
$source = Join-Path $PSScriptRoot 'lib/panel_fixture.rs'
$peer = Join-Path $folder 'shift-ui.exe'
& rustc $source --edition 2024 --crate-name panel_fixture -C lto=thin -C opt-level=1 -C strip=symbols -L "dependency=$deps" --extern "serde_json=$($library.FullName)" -o $peer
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
. (Join-Path $PSScriptRoot 'lib/AppFixture.ps1')
$appImage = Join-Path $state 'shiftapp-fixture.exe'
$gameImage = Join-Path $state 'shiftapp-game.exe'
$child = $core = $application = $testGame = $null
$window = [IntPtr]::Zero
try {
    [IO.File]::Copy($copy, $appImage)
    [IO.File]::Copy($copy, $gameImage)
    $application = Start-FixtureApp $appImage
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
    $steps = @('relief','repeat-relief','selected','game')
    if ($DockerStats) { $steps += 'counters' }
    foreach ($step in ($steps + 'navigate' + 'start-game' + 'stop-game' + 'done')) {
        $null = Wait-TestFile $step
        if ($step -in 'relief','repeat-relief') { Send-CoreMessage 0x312 5 }
        $expected = if ($step -eq 'game') { 'BelowNormal' } else { 'Normal' }
        $child.Refresh()
        if ($child.HasExited -or $child.PriorityClass -ne $expected) { throw "Wrong priority at $step." }
        $application.Refresh()
        $expectedApp = if ($step -in 'game', 'stop-game') { 'BelowNormal' } else { 'Normal' }
        if ($application.HasExited -or $application.PriorityClass -ne $expectedApp) { throw "Wrong app priority at $step." }
        if ($step -eq 'start-game') { $testGame = Start-FixtureApp $gameImage }
        if ($step -eq 'stop-game') {
            $testGame.Refresh()
            if ($testGame.HasExited -or $testGame.PriorityClass -ne 'Normal') { throw 'Game priority changed.' }
            Close-FixtureApp $testGame
            $testGame = $null
        }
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
        verified = 'manual relief, hotkey message, stale release, trace, agent settings, channel lifetime, projects, application rules, PID and creation, port, memory, stale identity, watch, game, live tail, recorded incident, locked group, work, clear, tray navigation, read-only servers, automatic game and work'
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
        Close-FixtureApp $testGame
        Close-FixtureApp $application
        foreach ($image in $gameImage,$appImage) {
            if (Test-Path -LiteralPath $image) { Remove-Item -LiteralPath $image }
        }
        foreach ($owned in $core,$child) {
            if ($null -eq $owned) { continue }
            try {
                if (!$owned.HasExited) { $owned.Kill(); $null = $owned.WaitForExit(5000) }
            } finally { $owned.Dispose() }
        }
    }
}
