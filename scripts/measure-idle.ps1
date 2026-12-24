#requires -Version 5.1
[CmdletBinding()]
param(
    [switch]$WithShift,
    [switch]$Recording,
    [string]$Exe = 'target\release\shift-core.exe',
    [ValidateRange(1, 2147483647)][int]$Seconds = 300,
    [ValidateRange(0, 2147483)][int]$Warmup = 10,
    [string]$OutputDirectory
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

function Resolve-ProjectPath([string]$Path) {
    if (![IO.Path]::IsPathRooted($Path)) { $Path = Join-Path $root $Path }
    [IO.Path]::GetFullPath($Path)
}

if (-not ('ShiftIdle.Native' -as [type])) {
    Add-Type -Namespace ShiftIdle -Name Native -MemberDefinition @'
        [System.Runtime.InteropServices.DllImport("kernel32.dll")]
        public static extern uint GetActiveProcessorCount(ushort group);
        [System.Runtime.InteropServices.DllImport("user32.dll")]
        public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
        [System.Runtime.InteropServices.DllImport("user32.dll", EntryPoint="PostMessageW", ExactSpelling=true)]
        public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);
'@
}

function Wait-CoreReady([Diagnostics.Process]$Process, [string]$Path) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.Elapsed.TotalSeconds -lt 15) {
        if ($Process.HasExited) { throw "Core exited during startup ($($Process.ExitCode))." }
        if ([IO.File]::Exists($Path)) {
            # A writer may still have ready.json open or only partially written.
            try {
                $info = [IO.File]::ReadAllText($Path) | ConvertFrom-Json
                if ($null -ne $info) { return $info }
            } catch { }
        }
        Start-Sleep -Milliseconds 50
    }
    throw 'Timed out waiting for ready.json.'
}

function Get-CoreWindow([Diagnostics.Process]$Process, $Ready) {
    if ($Process.HasExited -or $null -eq $Ready -or $Ready.pid -ne $Process.Id) {
        throw 'Missing or mismatched test process.'
    }
    $window = [IntPtr]::new([long]$Ready.hwnd)
    [uint32]$owner = 0
    $threadId = [ShiftIdle.Native]::GetWindowThreadProcessId($window, [ref]$owner)
    if (!$threadId -or $owner -ne $Process.Id) { throw 'Window does not belong to test process.' }
    $window
}

function Close-TestCore([Diagnostics.Process]$Process, $Ready) {
    try {
        $window = Get-CoreWindow $Process $Ready
        if (![ShiftIdle.Native]::PostMessage($window, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) {
            throw 'Could not post WM_CLOSE.'
        }
        if (!$Process.WaitForExit(5000)) { throw 'WM_CLOSE timed out.' }
        if ($Process.ExitCode -ne 0) { throw "Core exited with code $($Process.ExitCode)." }
    } finally {
        # On failed startup/shutdown use only the handle retained from Start-Process.
        if (!$Process.HasExited) {
            $Process.Kill()
            if (!$Process.WaitForExit(5000)) { throw 'Failed to stop the isolated test instance.' }
        }
    }
}

function Read-CoreSample([Diagnostics.Process]$Process, [Diagnostics.Stopwatch]$Clock) {
    $Process.Refresh()
    $cpu = $Process.TotalProcessorTime.Ticks
    $elapsed = $Clock.Elapsed.Ticks
    $utc = [DateTimeOffset]::UtcNow.ToString('o')
    if ($Process.HasExited) { throw 'Core exited before the end of measurement.' }
    [pscustomobject]@{
        utc = $utc
        elapsed_ticks = $elapsed
        cpu_ticks = $cpu
        working_set_bytes = $Process.WorkingSet64
        peak_working_set_bytes = $Process.PeakWorkingSet64
        private_bytes = $Process.PrivateMemorySize64
    }
}

function Measure-CoreIdle([Diagnostics.Process]$Process, $Report, [string]$Csv) {
    $writer = [IO.StreamWriter]::new($Csv, $false, [Text.Encoding]::ASCII)
    try {
        $writer.AutoFlush = $true
        $writer.WriteLine('utc,elapsed_ticks,cpu_ticks,working_set_bytes,peak_working_set_bytes,private_bytes')
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $first = Read-CoreSample $Process $clock
        $sample = $first
        $count = $sumWorking = $sumPrivate = $maxWorking = $maxPrivate = 0L
        $frequency = [TimeSpan]::TicksPerSecond
        $end = $first.elapsed_ticks + $Seconds * $frequency
        $next = $first.elapsed_ticks
        while ($true) {
            $writer.WriteLine((@($sample.utc, $sample.elapsed_ticks, $sample.cpu_ticks,
                $sample.working_set_bytes, $sample.peak_working_set_bytes, $sample.private_bytes) -join ','))
            $count++
            $sumWorking += $sample.working_set_bytes
            $sumPrivate += $sample.private_bytes
            $maxWorking = [Math]::Max($maxWorking, $sample.working_set_bytes)
            $maxPrivate = [Math]::Max($maxPrivate, $sample.private_bytes)
            if ($sample.elapsed_ticks -ge $end) { break }
            # Keep deadlines relative to the first sample, skipping missed ticks.
            do { $next += $frequency } while ($next -le $sample.elapsed_ticks)
            while ($next -gt $clock.Elapsed.Ticks) {
                $ms = [Math]::Ceiling(($next - $clock.Elapsed.Ticks) / [TimeSpan]::TicksPerMillisecond)
                if ($ms -gt 0 -and $Process.WaitForExit([int]$ms)) { throw 'Core exited during measurement.' }
            }
            $sample = Read-CoreSample $Process $clock
        }
        $elapsed = $sample.elapsed_ticks - $first.elapsed_ticks
        $cpu = $sample.cpu_ticks - $first.cpu_ticks
        $Report.started_utc = $first.utc
        $Report.finished_utc = $sample.utc
        $Report.samples = $count
        $Report.elapsed_seconds = $elapsed / $frequency
        $Report.cpu_seconds = $cpu / $frequency
        $Report.cpu_percent = 100.0 * $cpu / $elapsed / $Report.logical_processors
        $Report.mean_working_set_bytes = [Math]::Round($sumWorking / $count)
        $Report.max_working_set_bytes = $maxWorking
        # Process peak includes startup and warmup, unlike the observed maximum.
        $Report.lifetime_peak_working_set_bytes = $sample.peak_working_set_bytes
        $Report.mean_private_bytes = [Math]::Round($sumPrivate / $count)
        $Report.max_private_bytes = $maxPrivate
    } finally {
        $writer.Dispose()
    }
}

$Exe = Resolve-ProjectPath $Exe
if (![IO.File]::Exists($Exe)) { throw "Executable not found at $Exe" }
if (!$OutputDirectory) {
    $run = [DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss') + '-' + [Guid]::NewGuid().ToString('N')
    $OutputDirectory = "target\bench\$run"
}
$OutputDirectory = Resolve-ProjectPath $OutputDirectory
$state = Join-Path $OutputDirectory 'state'
$csv = Join-Path $OutputDirectory 'samples.csv'
$json = Join-Path $OutputDirectory 'summary.json'
if ([IO.Directory]::Exists($OutputDirectory) -and [IO.Directory]::GetFileSystemEntries($OutputDirectory).Length) {
    throw 'OutputDirectory must be new or empty.'
}
[void][IO.Directory]::CreateDirectory($state)
$report = [ordered]@{
    success = $false
    launched_utc = [DateTimeOffset]::UtcNow.ToString('o')
    exe = $Exe
    sha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
    version = [Diagnostics.FileVersionInfo]::GetVersionInfo($Exe).FileVersion
    os = [Environment]::OSVersion.VersionString
    powershell = $PSVersionTable.PSVersion.ToString()
    logical_processors = [ShiftIdle.Native]::GetActiveProcessorCount([uint16]::MaxValue)
    requested_seconds = $Seconds
    warmup_seconds = $Warmup
    sample_interval_seconds = 1
    ticks_per_second = [TimeSpan]::TicksPerSecond
    test_dir = $state
    panel_started = $false
    recording = $Recording.IsPresent
}
$core = $null
$ready = $null
$problems = @()
try {
    $arguments = @('--test-dir', ('"' + $state + '"'))
    if ($WithShift) { $arguments += '--test-shift' }
    $core = Start-Process -FilePath $Exe -ArgumentList $arguments -WorkingDirectory $state -WindowStyle Hidden -PassThru
    [void]$core.Handle
    $report.pid = $core.Id
    $ready = Wait-CoreReady $core (Join-Path $state 'ready.json')
    [void](Get-CoreWindow $core $ready)
    $report.mode = $ready.mode
    $report.target_pid = $ready.target_pid
    $report.tray = $ready.tray
    $report.hotkey_registered = $ready.hotkey_registered
    $report.keys = $ready.keys
    $report.test_shift = $ready.test_shift
    if ($ready.mode -ne 'work' -or $null -ne $ready.target_pid) { throw 'Expected work mode without a target.' }
    if ($ready.tray -isnot [bool] -or !$ready.tray) { throw 'Tray icon unavailable.' }
    if ($ready.hotkey_registered -isnot [bool]) { throw 'Missing hotkey registration status.' }
    if ($ready.keys.Count -ne 3 -or $ready.keys -contains $false) {
        throw 'Unable to register all three hotkeys. Close other ShiftApp instances before measuring.'
    }
    if ($Recording) {
        $window = Get-CoreWindow $core $ready
        if (![ShiftIdle.Native]::PostMessage($window, 0x0111, [IntPtr]113, [IntPtr]::Zero)) {
            throw 'Could not start diagnostics on the isolated test instance.'
        }
    }
    if ($core.WaitForExit($Warmup * 1000)) { throw 'Core exited during warmup.' }
    Measure-CoreIdle $core $report $csv
    if ([IO.Directory]::GetFiles($state, 'reply-*.json').Length) {
        throw 'A command interrupted the idle run.'
    }
} catch {
    $problems += $_.Exception.Message
} finally {
    if ($null -ne $core) {
        try { Close-TestCore $core $ready }
        catch { $problems += $_.Exception.Message }
        finally { $core.Dispose() }
    }
    $logs = Join-Path $state 'diagnostics'
    if ($Recording) {
        $files = @(Get-ChildItem -LiteralPath $logs -File -Filter 'shiftapp-*.csv' -ErrorAction SilentlyContinue)
        if (!$files.Count) { $problems += 'No diagnostic log written.' }
        else {
            $report.log_bytes = ($files | Measure-Object Length -Sum).Sum
            $report.log_rows = 0
            foreach ($file in $files) {
                $report.log_rows += [Math]::Max(0, ([IO.File]::ReadLines($file.FullName) | Measure-Object).Count - 1)
            }
            if (!$report.log_rows) { $problems += 'Empty diagnostic log.' }
        }
    } elseif (Test-Path -LiteralPath $logs) {
        $problems += 'Unexpected diagnostic directory while idle.'
    }
    $report.success = $problems.Count -eq 0 -and $report.Contains('elapsed_seconds')
    $report.errors = $problems
    $report | ConvertTo-Json | Set-Content -LiteralPath $json -Encoding UTF8
}

if (!$report.success) { throw "Measurement failed. See $json. $($problems -join ' / ')" }
Write-Output $json
