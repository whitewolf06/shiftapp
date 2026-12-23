#requires -Version 7.0
[CmdletBinding()]
param(
    [switch]$WithShift,
    [string]$Exe = (Join-Path $PSScriptRoot '../target/release/shift-core.exe'),
    [ValidateRange(1, 250)][int]$Cycles = 20,
    [ValidateRange(0, 100)][int]$WindowCycles = 0,
    [ValidateRange(2, 3600)][int]$OpenSeconds = 30
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'The panel benchmark needs Windows.' }
if (!('ShiftPanelBench.Probe' -as [type])) {
    Add-Type -LiteralPath (Join-Path $PSScriptRoot 'lib/PanelProbe.cs')
}
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$panel = (Resolve-Path -LiteralPath (Join-Path (Split-Path -Parent $Exe) 'shift-ui.exe')).ProviderPath
$root = Split-Path -Parent $PSScriptRoot
$run = [DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss') + '-' + [Guid]::NewGuid().ToString('N')
$folder = Join-Path $root "target/panel/$run"
$state = Join-Path $folder 'state'
$summary = Join-Path $folder 'summary.json'
$null = [IO.Directory]::CreateDirectory($state)

function Read-Marker([string]$Name) {
    $path = Join-Path $state $Name
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.ElapsedMilliseconds -lt 15000) {
        if ($core.HasExited) { throw "Core exited with code $($core.ExitCode)." }
        if ([IO.File]::Exists($path)) {
            # A newly published file may still have a writer's exclusive handle on Windows.
            try { $json = [IO.File]::ReadAllText($path) }
            catch [IO.IOException] {
                if (($_.Exception.GetBaseException().HResult -band 0xffff) -notin 2, 32, 33) { throw }
                [Threading.Thread]::Sleep(5)
                continue
            }
            $data = $json | ConvertFrom-Json
            if ($data.PSObject.Properties['error'] -and $data.error) { throw $data.error }
            if (!$data.pid -or !$data.hwnd) { throw "Invalid panel benchmark marker $Name." }
            return $data
        }
        [Threading.Thread]::Sleep(5)
    }
    throw "Timeout waiting for $Name."
}

function Get-TimingStatistics([double[]]$Values) {
    $sorted = @($Values | Sort-Object)
    $count = $sorted.Count
    $left = [int][Math]::Floor(($count - 1) / 2)
    $right = [int][Math]::Floor($count / 2)
    [ordered]@{
        count = $count
        median_ms = [Math]::Round(($sorted[$left] + $sorted[$right]) / 2, 3)
        p95_ms = [Math]::Round($sorted[[Math]::Ceiling(0.95 * $count) - 1], 3)
        max_ms = [Math]::Round($sorted[-1], 3)
        samples_ms = $Values
    }
}

function Get-MemoryStatistics($Samples, [string]$Prefix) {
    $working = $Samples | Measure-Object -Property ($Prefix + '_working_set_bytes') -Average -Maximum
    $privateMemory = $Samples | Measure-Object -Property ($Prefix + '_private_bytes') -Average -Maximum
    [ordered]@{
        mean_working_set_bytes = [Math]::Round($working.Average)
        max_working_set_bytes = $working.Maximum
        mean_private_bytes = [Math]::Round($privateMemory.Average)
        max_private_bytes = $privateMemory.Maximum
    }
}

function Measure-PanelUsage([int]$PanelId, [int]$Seconds) {
    $samples = [Collections.Generic.List[object]]::new()
    $first = $probe.Read($PanelId)
    $samples.Add($first)
    $frequency = [TimeSpan]::TicksPerSecond
    $last = $first
    while ($last.elapsed_ticks - $first.elapsed_ticks -lt $Seconds * $frequency) {
        if ($core.WaitForExit(1000)) { throw 'Core exited during measurement.' }
        $last = $probe.Read($PanelId)
        $samples.Add($last)
    }
    $elapsed = $last.elapsed_ticks - $first.elapsed_ticks
    $coreTime = $last.core_cpu_ticks - $first.core_cpu_ticks
    $jobTime = $last.job_cpu_ticks - $first.job_cpu_ticks
    $capacity = $elapsed * $report.logical_processors
    $result = [ordered]@{
        elapsed_seconds = $elapsed / $frequency
        core_cpu_percent = 100.0 * $coreTime / $capacity
        core = Get-MemoryStatistics $samples 'core'
        samples = $samples.ToArray()
    }
    if ($PanelId) {
        $result.panel_cpu_percent = 100.0 * [Math]::Max([long]0, [long]($jobTime - $coreTime)) / $capacity
        $result.panel = Get-MemoryStatistics $samples 'panel'
        $result.ui = Get-MemoryStatistics $samples 'ui'
        $result.webview = Get-MemoryStatistics $samples 'webview'
    }
    return $result
}

$runs = [Collections.Generic.List[object]]::new()
$report = [ordered]@{
    success = $false
    launched_utc = [DateTimeOffset]::UtcNow.ToString('o')
    exe = $Exe
    sha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
    panel_exe = $panel
    panel_sha256 = (Get-FileHash -LiteralPath $panel -Algorithm SHA256).Hash
    test_dir = $state
    test_shift = $WithShift.IsPresent
    os = [Environment]::OSVersion.VersionString
    logical_processors = [ShiftPanelBench.Probe]::GetActiveProcessorCount([uint16]::MaxValue)
    ticks_per_second = [TimeSpan]::TicksPerSecond
    requested_reopens = $Cycles
    requested_open_seconds = $OpenSeconds
    timing = 'Synthetic WM_COMMAND to first frame and initial page data markers, including file notification.'
    memory = 'Panel includes shift-ui and WebView2. Summed working sets may count shared pages repeatedly.'
    cpu = 'Job CPU delta less core CPU delta, divided by elapsed time and logical processor count.'
    runs = $runs
    errors = @()
}
$core = $probe = $null
try {
    $arguments = @('--test-dir', ('"' + $state + '"'))
    if ($WithShift) { $arguments += '--test-shift' }
    $startup = [Diagnostics.Stopwatch]::StartNew()
    $core = Start-Process -FilePath $Exe -ArgumentList $arguments -WorkingDirectory $state -WindowStyle Hidden -PassThru
    $null = $core.SafeHandle
    $report.pid = $core.Id
    $ready = Read-Marker 'ready.json'
    $report.core_ready_ms = $startup.Elapsed.TotalMilliseconds
    if ($ready.pid -ne $core.Id -or $ready.mode -ne 'work' -or $null -ne $ready.target_pid) {
        throw 'Unexpected test session or target.'
    }
    $probe = [ShiftPanelBench.Probe]::new($core, [long]$ready.hwnd, $panel)
    if (!$ready.tray -or $ready.keys.Count -ne 3 -or $ready.keys -contains $false) {
        throw 'Missing tray icon or hotkeys. Try -WithShift if ShiftApp is running.'
    }
    $report.before = Measure-PanelUsage 0 3
    for ($number = 1; $number -le $Cycles + 1; $number++) {
        $timing = $probe.Open($state, $number)
        $paint = Read-Marker "panel-paint-$number.json"
        $load = Read-Marker "panel-load-$number.json"
        if ($paint.pid -ne $load.pid -or $paint.hwnd -ne $load.hwnd) { throw 'Panel identity mismatch.' }
        $probe.Verify([int]$paint.pid, [long]$paint.hwnd)
        $runData = [ordered]@{
            number = $number
            pid = $paint.pid
            paint_ms = $timing[0]
            load_ms = $timing[1]
            loaded = $probe.Read([int]$paint.pid)
        }
        $runs.Add([pscustomobject]$runData)
        if ($number -eq $Cycles + 1) {
            $report.open = Measure-PanelUsage ([int]$paint.pid) $OpenSeconds
            if ($WindowCycles) {
                $down = [Collections.Generic.List[double]]::new()
                $up = [Collections.Generic.List[double]]::new()
                for ($i = 0; $i -lt $WindowCycles; $i++) {
                    $down.Add($probe.Minimized($paint.pid, $paint.hwnd, $true))
                    [Threading.Thread]::Sleep(400)
                    if ($i -eq 0) {
                        $report.minimized = Measure-PanelUsage ([int]$paint.pid) $OpenSeconds
                    }
                    $up.Add($probe.Minimized($paint.pid, $paint.hwnd, $false))
                    [Threading.Thread]::Sleep(400)
                }
                $report.minimize = Get-TimingStatistics $down
                $report.restore = Get-TimingStatistics $up
            }
        }
        $closed = $probe.Close([int]$paint.pid, [long]$paint.hwnd)
        $runs[-1] | Add-Member -NotePropertyName close_ms -NotePropertyValue $closed
        # The core needs to consume its child exit notification before the next command.
        [Threading.Thread]::Sleep(200)
    }
    $report.after = Measure-PanelUsage 0 3
    $report.first_paint_ms = $runs[0].paint_ms
    $report.first_load_ms = $runs[0].load_ms
    $warm = @($runs | Select-Object -Skip 1)
    $report.reopen_paint = Get-TimingStatistics $warm.paint_ms
    $report.reopen_load = Get-TimingStatistics $warm.load_ms
    $report.close = Get-TimingStatistics $runs.close_ms
    $report.verified_closures = $runs.Count
} catch {
    $report.errors += $_.Exception.Message
} finally {
    try {
        if ($null -ne $core) {
            if ($null -ne $probe -and !$core.HasExited) { $probe.Exit() }
            if (!$core.WaitForExit(5000)) { throw 'Core WM_CLOSE timeout.' }
            if ($core.ExitCode -ne 0) { throw "Core exited with code $($core.ExitCode)." }
            if (Test-Path -LiteralPath (Join-Path $state 'recovery.json')) { throw 'Unexpected recovery journal.' }
        }
    } catch { $report.errors += $_.Exception.Message }
    finally {
        try {
            # Closing the job cleans up only our isolated test processes on failure.
            if ($null -ne $probe) { $probe.Dispose() }
            if ($null -ne $core -and !$core.HasExited) {
                if ($null -eq $probe) { $core.Kill() }
                if (!$core.WaitForExit(5000)) { throw 'Test process failed to exit.' }
            }
        } catch { $report.errors += $_.Exception.Message }
        if ($null -ne $core) { $core.Dispose() }
    }
    $report.finished_utc = [DateTimeOffset]::UtcNow.ToString('o')
    $report.success = !$report.errors.Count -and $report.Contains('verified_closures')
    $report | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $summary -Encoding utf8
}
if (!$report.success) { throw "Panel benchmark failed. See $summary. $($report.errors -join ' / ')" }
Write-Output $summary
