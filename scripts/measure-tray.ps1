#requires -Version 7.0
[CmdletBinding()]
param(
    [switch]$WithShift,
    [switch]$FirstOnly,
    [string]$Exe = (Join-Path $PSScriptRoot '../target/release/shift-core.exe'),
    [ValidateRange(20, 1000)][int]$Cycles = 30,
    [ValidateRange(2, 3600)][int]$OpenSeconds = 15
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'The tray benchmark needs Windows.' }
if (!('ShiftTrayBench.Probe' -as [type])) {
    Add-Type -LiteralPath (Join-Path $PSScriptRoot 'lib/TrayProbe.cs')
}
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$root = Split-Path -Parent $PSScriptRoot
$run = [DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss') + '-' + [Guid]::NewGuid().ToString('N')
$series = if ($FirstOnly) { 'tray-starts' } else { 'tray' }
$folder = Join-Path $root "target/$series/$run"
$state = Join-Path $folder 'state'
$summary = Join-Path $folder 'summary.json'
$null = [IO.Directory]::CreateDirectory($state)

function Wait-CoreReply([int]$Sequence, [string]$Mode) {
    $file = if ($Sequence -eq 0) { 'ready.json' } else { "reply-$($core.Id)-$Sequence.json" }
    $path = Join-Path $state $file
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.ElapsedMilliseconds -lt 15000) {
        if ($core.HasExited) { throw "Test core exited with code $($core.ExitCode)." }
        if ([IO.File]::Exists($path)) {
            # A just-published file can still have an exclusive handle on Windows.
            try { $json = [IO.File]::ReadAllText($path) }
            catch [IO.IOException] {
                if (($_.Exception.GetBaseException().HResult -band 0xffff) -notin 2, 32, 33) { throw }
                [Threading.Thread]::Sleep(5)
                continue
            }
            $reply = $json | ConvertFrom-Json
            if ($reply.error) { throw $reply.error }
            if ($reply.pid -ne $core.Id -or $reply.sequence -ne $Sequence -or $reply.mode -cne $Mode) {
                throw "Unexpected response in $file."
            }
            if (!$reply.tray -or $reply.keys.Count -ne 3 -or $reply.keys -contains $false) {
                throw 'Missing tray icon or hotkeys. Try -WithShift if ShiftApp is running.'
            }
            return $reply
        }
        [Threading.Thread]::Sleep(5)
    }
    throw "Timeout waiting for $file."
}

function Read-TraySample {
    $core.Refresh()
    if ($core.HasExited) { throw 'Test core exited during measurement.' }
    $cpu = $core.TotalProcessorTime.Ticks
    [pscustomobject]@{
        elapsed_ticks = $clock.Elapsed.Ticks
        cpu_ticks = $cpu
        working_set_bytes = $core.WorkingSet64
        private_bytes = $core.PrivateMemorySize64
        handles = $core.HandleCount
        gdi = [ShiftTrayBench.Probe]::GetGuiResources($core.Handle, 0)
        user = [ShiftTrayBench.Probe]::GetGuiResources($core.Handle, 1)
    }
}

function Get-OpenStatistics([double[]]$Values) {
    if ($Values -contains -1) { return $null }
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

function Measure-TrayUsage([bool]$Visible) {
    if ($Visible) { $null = $probe.Open() }
    $probe.Verify($Visible)
    $samples = [Collections.Generic.List[object]]::new()
    $first = Read-TraySample
    $samples.Add($first)
    $frequency = [TimeSpan]::TicksPerSecond
    $end = $first.elapsed_ticks + $OpenSeconds * $frequency
    $next = $first.elapsed_ticks
    $last = $first
    while ($last.elapsed_ticks -lt $end) {
        do { $next += $frequency } while ($next -le $last.elapsed_ticks)
        $waitMs = [Math]::Ceiling(($next - $clock.Elapsed.Ticks) / [TimeSpan]::TicksPerMillisecond)
        if ($waitMs -gt 0 -and $core.WaitForExit([int]$waitMs)) { throw 'Test core exited while sampling.' }
        $probe.Verify($Visible)
        $last = Read-TraySample
        $samples.Add($last)
    }
    if ($Visible) { $probe.Close() }
    $elapsed = $last.elapsed_ticks - $first.elapsed_ticks
    $cpu = $last.cpu_ticks - $first.cpu_ticks
    $working = $samples | Measure-Object working_set_bytes -Average -Maximum
    $privateMemory = $samples | Measure-Object private_bytes -Average -Maximum
    [ordered]@{
        elapsed_seconds = $elapsed / $frequency
        cpu_seconds = $cpu / $frequency
        cpu_percent = 100.0 * $cpu / $elapsed / $report.logical_processors
        mean_working_set_bytes = [Math]::Round($working.Average)
        max_working_set_bytes = $working.Maximum
        mean_private_bytes = [Math]::Round($privateMemory.Average)
        max_private_bytes = $privateMemory.Maximum
        samples = $samples.ToArray()
    }
}

function Save-PopupFrame([string]$Name) {
    # Render just this popup's client area to an in-memory RGB bitmap.
    [Threading.Thread]::Sleep(1400)
    $size = $probe.Size()
    $bitmap = [Drawing.Bitmap]::new($size[0], $size[1], [Drawing.Imaging.PixelFormat]::Format32bppRgb)
    try {
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        try {
            $dc = $graphics.GetHdc()
            try { $probe.DrawInto($dc) } finally { $graphics.ReleaseHdc($dc) }
        } finally { $graphics.Dispose() }
        $first = $bitmap.GetPixel(0, 0).ToArgb()
        $changed = $false
        for ($y = 5; $y -lt $size[1] -and !$changed; $y += 8) {
            for ($x = 5; $x -lt $size[0]; $x += 8) {
                if ($bitmap.GetPixel($x, $y).ToArgb() -ne $first) { $changed = $true; break }
            }
        }
        if (!$changed) { throw "PrintWindow returned a blank $Name frame." }
        $bitmap.Save((Join-Path $folder "$Name.png"), [Drawing.Imaging.ImageFormat]::Png)
    } finally { $bitmap.Dispose() }
}

function Set-DemoMode([bool]$Game, [int]$Sequence, [switch]$Click, [switch]$Hotkey) {
    $mode = if ($Game) { 'game' } else { 'work' }
    $expected = if ($Game) { 'BelowNormal' } else { 'Normal' }
    if ($Click) { $probe.ClickMode($Game) }
    elseif ($Hotkey) { $probe.Hotkey($Game, $WithShift.IsPresent) }
    else { $probe.SelectMode($Game) }
    $result = Wait-CoreReply $Sequence $mode
    $demo.Refresh()
    if ($result.target_pid -ne $demo.Id -or $demo.HasExited -or $demo.PriorityClass -ne $expected) {
        throw "Unexpected demo PID or priority after switching to $mode."
    }
    $probe.Verify($true)
}

$report = [ordered]@{
    success = $false
    launched_utc = [DateTimeOffset]::UtcNow.ToString('o')
    exe = $Exe
    sha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
    test_dir = $state
    test_shift = $WithShift.IsPresent
    os = [Environment]::OSVersion.VersionString
    logical_processors = [ShiftTrayBench.Probe]::GetActiveProcessorCount([uint16]::MaxValue)
    ticks_per_second = [TimeSpan]::TicksPerSecond
    first_only = $FirstOnly.IsPresent
    requested_cycles = if ($FirstOnly) { 0 } else { $Cycles }
    requested_open_seconds = if ($FirstOnly) { 0 } else { $OpenSeconds }
    timing = 'Synthetic shell callback to visible WM_PAINT + GdiFlush marker, observer polling included'
    barrier = 'Callback to observer DwmFlush return, not a physical presentation time'
    errors = @()
}
$clock = [Diagnostics.Stopwatch]::StartNew()
$core = $probe = $demo = $null
try {
    $arguments = @('--test-dir', ('"' + $state + '"'))
    if ($WithShift) { $arguments += '--test-shift' }
    $core = Start-Process -FilePath $Exe -ArgumentList $arguments -WorkingDirectory $state -WindowStyle Hidden -PassThru
    $null = $core.SafeHandle
    $report.pid = $core.Id
    $ready = Wait-CoreReply 0 'work'
    if ($null -ne $ready.target_pid) { throw 'Expected startup without a target.' }
    $probe = [ShiftTrayBench.Probe]::new($ready.hwnd, $ready.popup_hwnd, $core.Id)
    $report.before = Read-TraySample
    $first = $probe.Open()
    $report.first_paint_ms = $first[0]
    $report.first_barrier_ms = if ($first[1] -ge 0) { $first[1] } else { $null }
    $report.first_open = Read-TraySample
    $probe.Close()
    $report.after_first_close = Read-TraySample
    if (!$FirstOnly) {
        $paints = [Collections.Generic.List[double]]::new()
        $barriers = [Collections.Generic.List[double]]::new()
        for ($i = 0; $i -lt $Cycles; $i++) {
            [Threading.Thread]::Sleep(80)
            $measurement = $probe.Open()
            $paints.Add($measurement[0])
            $barriers.Add($measurement[1])
            $probe.Close()
        }
        $report.after_cycles = Read-TraySample
        $report.warm_paint = Get-OpenStatistics $paints.ToArray()
        $report.warm_barrier = Get-OpenStatistics $barriers.ToArray()
        $report.open = Measure-TrayUsage $true
        [Threading.Thread]::Sleep(200)
        $report.after_close = Read-TraySample
        $report.closed = Measure-TrayUsage $false
        $report.lifetime_peak_working_set_bytes = $core.PeakWorkingSet64

        # Only exercise input routes and capture the popup after all timing samples.
        $probe.CheckDismissal()
        $report.dismissal_test = 'Escape, close button, WA_INACTIVE'
        $probe.Demo()
        $demoState = Wait-CoreReply 1 'work'
        $demo = [Diagnostics.Process]::GetProcessById($demoState.target_pid)
        $null = $demo.SafeHandle
        if ($demo.Path -ne $Exe -or $demo.Id -eq $core.Id -or $demo.PriorityClass -ne 'Normal') {
            throw 'Invalid test child.'
        }
        $null = $probe.Open()
        Save-PopupFrame 'work'
        $probe.Click(130,351)
        Save-PopupFrame 'awake-off'
        $probe.Click(180,179)
        Save-PopupFrame 'awake-three'
        $probe.Click(55,179)
        $probe.Click(30,30)
        Save-PopupFrame 'awake-extended'
        $probe.Click(130,351)
        $probe.Click(176,406)
        $probe.Click(30,30)
        Set-DemoMode $true 2
        Save-PopupFrame 'game'
        Set-DemoMode $false 3
        $report.keyboard_test = 'Normal -> BelowNormal -> Normal'
        $probe.SwitchTheme()
        Save-PopupFrame 'work-light'
        if ([IO.File]::ReadAllText((Join-Path $state 'tray-theme.txt')) -ne 'light') {
            throw 'Theme switch failed.'
        }
        Set-DemoMode $true 4 -Click
        Save-PopupFrame 'game-light'
        $probe.Click(130,351)
        Save-PopupFrame 'awake-light'
        $probe.Click(30,30)
        Set-DemoMode $false 5 -Click
        $report.mouse_test = 'Normal -> BelowNormal -> Normal'
        Set-DemoMode $true 6 -Hotkey
        Set-DemoMode $false 7 -Hotkey
        $report.hotkey_test = 'Normal -> BelowNormal -> Normal'
        $probe.Close()
    }
} catch {
    $report.errors += $_.Exception.Message
} finally {
    try {
        if ($null -ne $core) {
            if ($null -ne $probe -and !$core.HasExited) { $probe.Exit() }
            if (!$core.WaitForExit(5000)) { throw 'Timeout on WM_CLOSE.' }
            if ($core.ExitCode -ne 0) { throw "Core exited with code $($core.ExitCode)." }
            if ($null -ne $demo -and !$demo.WaitForExit(5000)) { throw 'Demo child still running.' }
            if (Test-Path -LiteralPath (Join-Path $state 'recovery.json')) { throw 'Journal left behind.' }
        }
    } catch {
        $report.errors += $_.Exception.Message
    } finally {
        try {
            # Only the instance held from Start-Process. The demo child exits on stdin EOF.
            if ($null -ne $core -and !$core.HasExited) {
                $core.Kill()
                if (!$core.WaitForExit(5000)) { throw 'Failed to stop the isolated instance.' }
            }
        } catch { $report.errors += $_.Exception.Message }
        if ($null -ne $core) { $core.Dispose() }
        if ($null -ne $demo) { $demo.Dispose() }
    }
    $report.finished_utc = [DateTimeOffset]::UtcNow.ToString('o')
    $report.success = !$report.errors.Count -and $report.Contains('after_first_close') -and
        ($FirstOnly -or $report.Contains('hotkey_test'))
    $report | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $summary -Encoding utf8
}
if (!$report.success) { throw "Tray benchmark failed. See $summary. $($report.errors -join ' / ')" }
Write-Output $summary
