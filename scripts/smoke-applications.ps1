#requires -Version 7.0
[CmdletBinding()]
param(
    [string]$Exe = (Join-Path $PSScriptRoot '../target/release/shift-core.exe'),
    [ValidateRange(1, 100)][int]$Cycles = 20,
    [ValidateRange(5, 600)][int]$Seconds = 30,
    [switch]$WithShift
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'This smoke test needs Windows.' }
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$state = Join-Path (Split-Path -Parent $PSScriptRoot) ('target/smoke-applications/' + [guid]::NewGuid().ToString('N'))
$null = [IO.Directory]::CreateDirectory($state)
$fixture = Join-Path $state 'shiftapp-fixture.exe'
$children = [Collections.Generic.List[Diagnostics.Process]]::new()
$session = @{ Core = $null; Hwnd = 0L }
if (!('ShiftAppSmoke.Window' -as [type])) {
    Add-Type -Namespace ShiftAppSmoke -Name Window -MemberDefinition @'
        [System.Runtime.InteropServices.DllImport("user32.dll")]
        public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint owner);
        [System.Runtime.InteropServices.DllImport("user32.dll", ExactSpelling=true)]
        public static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp);
        [System.Runtime.InteropServices.DllImport("kernel32.dll")]
        static extern bool GetProcessInformation(IntPtr h, int info, ref Power power, int size);
        struct Power { public uint version, control, state; }
        public static int Speed(IntPtr h) {
            Power power = new Power { version = 1 };
            if (!GetProcessInformation(h, 4, ref power, 12)) return -1;
            return (power.control & 1) == 0 ? 0 : 1 + (int)(power.state & 1);
        }
'@
}

. (Join-Path $PSScriptRoot 'lib/AppFixture.ps1')

function Start-AppTestCore([string]$Mode = '') {
    if ($Mode) {
        $rules = ConvertTo-Json -InputObject @(@{ path = $fixture; mode = $Mode })
        [IO.File]::WriteAllText((Join-Path $state 'applications-v1.json'), $rules)
    }
    $arguments = @('--test-dir', ('"' + $state + '"'))
    if ($WithShift) { $arguments += '--test-shift' }
    $core = Start-Process -FilePath $Exe -ArgumentList $arguments -WorkingDirectory $state -WindowStyle Hidden -PassThru
    $session.Core = $core
    $null = $core.SafeHandle
    $path = Join-Path $state 'ready.json'
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.ElapsedMilliseconds -lt 15000) {
        if ($core.HasExited) { throw "Test core failed to start ($($core.ExitCode))." }
        try {
            # Allow the new core to replace the previous acknowledgement on restart.
            $file = [IO.File]::Open($path, 'Open', 'Read', [IO.FileShare]'ReadWrite, Delete')
            $reader = [IO.StreamReader]::new($file)
            try { $data = ConvertFrom-Json -InputObject ($reader.ReadToEnd()) }
            finally { $reader.Dispose() }
            if ($data.pid -eq $core.Id) {
                if ($data.error -or !$data.tray -or $data.mode -ne 'work' -or
                    $data.keys.Count -ne 3 -or $data.keys -contains $false) { throw "Startup failed: $data" }
                $session.Hwnd = [long]$data.hwnd
                return
            }
        } catch [IO.IOException] { } # Missing or briefly locked during replacement.
        [Threading.Thread]::Sleep(10)
    }
    throw 'Tray did not start in time.'
}

function Send-AppCommand([int]$Command) {
    $window = [IntPtr]::new($session.Hwnd)
    $owner = 0U
    if ($session.Core.HasExited -or ![ShiftAppSmoke.Window]::GetWindowThreadProcessId($window, [ref]$owner) -or
        $owner -ne $session.Core.Id -or ![ShiftAppSmoke.Window]::PostMessageW($window,0x111,[IntPtr]$Command,[IntPtr]::Zero)) {
        throw 'Unexpected test window or failed message.'
    }
}

function Close-AppTestCore([switch]$Crash) {
    $core = $session.Core
    if ($Crash) { $core.Kill() } else { Send-AppCommand 104 }
    if (!$core.WaitForExit(15000)) { throw 'Test core failed to exit.' }
    if (!$Crash -and $core.ExitCode) { throw "Test core exited with $($core.ExitCode)." }
    $core.Dispose()
    $session.Core = $null
}

function Wait-FixtureSetting($Child, [string]$Priority, [int]$Speed = -1) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ($Child.HasExited) { throw 'Fixture exited unexpectedly.' }
        $Child.Refresh()
        if ($Child.PriorityClass -eq $Priority -and
            ($Speed -eq -1 -or [ShiftAppSmoke.Window]::Speed($Child.Handle) -eq $Speed)) { return }
        [Threading.Thread]::Sleep(2)
    } while ($timer.ElapsedMilliseconds -lt 7000)
    throw "Expected $Priority and speed $Speed for fixture $($Child.Id), got $($Child.PriorityClass) and $([ShiftAppSmoke.Window]::Speed($Child.Handle))."
}

function Measure-AppToggle([int]$Command, [string]$Expected) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    Send-AppCommand $Command
    Wait-FixtureSetting $primary $Expected
    $timer.Elapsed.TotalMilliseconds
}

function Get-AppTimes($Values) {
    $ordered = @($Values | Sort-Object)
    @{ p50 = [math]::Round($ordered[[math]::Ceiling($Cycles / 2) - 1], 1)
       p95 = [math]::Round($ordered[[math]::Ceiling($Cycles * .95) - 1], 1) }
}

try {
    Copy-Item -LiteralPath $Exe -Destination $fixture
    $primary = Start-FixtureApp $fixture
    $children.Add($primary)
    Start-AppTestCore low
    $null = Measure-AppToggle 102 BelowNormal
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $late = Start-FixtureApp $fixture
    $children.Add($late)
    Wait-FixtureSetting $late BelowNormal
    $lateMs = $timer.ElapsedMilliseconds
    $late.PriorityClass = 'AboveNormal'
    $null = Measure-AppToggle 101 Normal
    Wait-FixtureSetting $late AboveNormal
    $late.StandardInput.Close()
    if (!$late.WaitForExit(5000)) { throw 'Second fixture failed to close.' }
    $game = @()
    $work = @()
    for ($i = 0; $i -lt $Cycles; $i++) {
        $game += Measure-AppToggle 102 BelowNormal
        $work += Measure-AppToggle 101 Normal
    }
    $null = Measure-AppToggle 102 BelowNormal
    Start-Sleep -Seconds 2
    $core = $session.Core
    $core.Refresh()
    $before = $core.TotalProcessorTime
    $timer.Restart()
    $peak = $core.WorkingSet64
    do {
        Start-Sleep -Seconds 1
        if ($core.HasExited) { throw 'Unexpected exit during measurement.' }
        $core.Refresh()
        $peak = [math]::Max($peak, $core.WorkingSet64)
    } while ($timer.Elapsed.TotalSeconds -lt $Seconds)
    $usage = ($core.TotalProcessorTime - $before).TotalSeconds * 100 / $timer.Elapsed.TotalSeconds / [Environment]::ProcessorCount
    $elapsed = $timer.Elapsed.TotalSeconds
    Close-AppTestCore -Crash
    Wait-FixtureSetting $primary BelowNormal
    Start-AppTestCore
    Wait-FixtureSetting $primary Normal
    $null = Measure-AppToggle 102 BelowNormal
    Close-AppTestCore
    Wait-FixtureSetting $primary Normal
    $speed = [ShiftAppSmoke.Window]::Speed($primary.Handle)
    $eco = 'unsupported or already enabled'
    if ($speed -in 0, 1) {
        Start-AppTestCore eco
        Send-AppCommand 102
        Wait-FixtureSetting $primary Normal 2
        Send-AppCommand 101
        Wait-FixtureSetting $primary Normal $speed
        Close-AppTestCore
        $eco = 'applied and restored'
    }
    $journal = Get-Content -Raw -LiteralPath (Join-Path $state 'applications-recovery-v1.json')
    if ($journal.Trim() -ne '[]') { throw 'Outstanding recovery entries.' }
    $report = [ordered]@{
        sha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
        cycles = $Cycles; game_ms = Get-AppTimes $game; work_ms = Get-AppTimes $work
        late_ms = $lateMs; game_idle_seconds = [math]::Round($elapsed, 2); cpu_pct = [math]::Round($usage, 4)
        peak_working_set_mib = [math]::Round($peak / 1MB, 2); manual_override = 'preserved'
        crash_recovery = 'ok'; normal_exit = 'ok'; eco = $eco
    } | ConvertTo-Json -Compress
    [IO.File]::WriteAllText((Join-Path $state 'summary.json'), $report)
    $report
} finally {
    if ($session.Core) {
        if (!$session.Core.HasExited) { $session.Core.Kill(); $session.Core.WaitForExit() }
        $session.Core.Dispose()
    }
    foreach ($child in $children) { Close-FixtureApp $child }
    if (Test-Path -LiteralPath $fixture) { Remove-Item -LiteralPath $fixture }
}
