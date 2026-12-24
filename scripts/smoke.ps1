#requires -Version 7.0
[CmdletBinding()]
param(
    [switch]$WithShift,
    [string]$Exe = (Join-Path $PSScriptRoot '../target/release/shift-core.exe'),
    [ValidateRange(1, 1000)][int]$Cycles = 20
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'This smoke test needs Windows.' }
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$root = Split-Path -Parent $PSScriptRoot
$folder = Join-Path $root ('target/smoke/' + [Guid]::NewGuid().ToString('N'))
$null = [IO.Directory]::CreateDirectory($folder)

if (-not ('ShiftSmoke.Window' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

namespace ShiftSmoke {
    public static class Window {
        [DllImport("user32.dll")]
        static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint owner);
        [DllImport("user32.dll", SetLastError = true, ExactSpelling = true)]
        static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp);

        public static void Post(long hwnd, uint expected, uint msg, int wp, int lp) {
            IntPtr window = new IntPtr(hwnd);
            if (hwnd <= 0 || GetWindowThreadProcessId(window, out uint owner) == 0 || owner != expected)
                throw new InvalidOperationException("Refusing to post to an unowned window.");
            if (!PostMessageW(window, msg, new IntPtr(wp), new IntPtr(lp)))
                throw new Win32Exception(Marshal.GetLastWin32Error());
        }
    }
}
'@
}

$session = @{ Core = $null; Hwnd = 0L; Sequence = -1L; Demo = $null }
$sleepers = [Collections.Generic.List[Diagnostics.Process]]::new()
$wmCommand = 0x111
$wmHotkey = 0x312
$wmClose = 0x10
$hotkeyData = (0x79 -shl 16) -bor 3

function Assert-TestPriorities([string]$Mode) {
    $expected = if ($Mode -eq 'game') { 'BelowNormal' } else { 'Normal' }
    foreach ($child in $sleepers) {
        $child.Refresh()
        if ($child.HasExited) { throw "Sleeper $($child.Id) exited early." }
    }
    $first = $sleepers[0].PriorityClass
    $second = $sleepers[1].PriorityClass
    if ($first -ne $expected -or $second -ne 'Normal') {
        throw "Mode $Mode expected $expected/Normal, observed $first/$second."
    }
}

function Wait-TestMode([string]$Mode) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $file = if ($session.Sequence -lt 0) { 'ready.json' }
            else { "reply-$($session.Core.Id)-$($session.Sequence + 1).json" }
    $ready = Join-Path $folder $file
    while ($timer.ElapsedMilliseconds -lt 10000) {
        if ($session.Core.HasExited) {
            throw "Core exited early with code $($session.Core.ExitCode) while waiting for $Mode."
        }
        $snapshot = $null
        try {
            if ([IO.File]::Exists($ready)) {
                $snapshot = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($ready))
            }
        } catch [IO.FileNotFoundException] { }
        # A restart can leave the previous instance's snapshot in the directory.
        if ($null -ne $snapshot -and $snapshot.pid -eq $session.Core.Id -and
            $snapshot.sequence -gt $session.Sequence) {
            if ($snapshot.error) { throw "Core reported: $($snapshot.error)" }
            if ($Mode -eq 'demo') {
                $session.Demo = [Diagnostics.Process]::GetProcessById($snapshot.target_pid)
                if ($session.Demo.Path -ne $Exe -or $session.Demo.Id -eq $session.Core.Id) {
                    throw 'Invalid demo child.'
                }
                $Mode = 'work'
            }
            $target = if ($null -eq $session.Demo) { $sleepers[0] } else { $session.Demo }
            if ($snapshot.target_pid -ne $target.Id) { throw 'Unexpected test target PID.' }
            if ($snapshot.mode -cne $Mode) { throw "Expected $Mode, observed $($snapshot.mode)." }
            if ($snapshot.keys.Count -ne 3 -or $snapshot.keys -contains $false) {
                throw 'Hotkey registration failed. Check for another registered instance.'
            }
            if ($snapshot.tray -isnot [bool] -or !$snapshot.tray) { throw 'Tray icon not registered.' }
            $session.Hwnd = [long]$snapshot.hwnd
            $session.Sequence = [long]$snapshot.sequence
            if ($null -eq $session.Demo) {
                Assert-TestPriorities $Mode
            } else {
                Assert-TestPriorities 'work'
                $target.Refresh()
                $expected = if ($Mode -eq 'game') { 'BelowNormal' } else { 'Normal' }
                if ($target.PriorityClass -ne $expected) { throw 'Unexpected demo priority.' }
            }
            return
        }
        [Threading.Thread]::Sleep(2)
    }
    throw "Timeout waiting for mode $Mode after sequence $($session.Sequence) in $folder."
}

function Start-TestCore {
    $session.Hwnd = 0L
    $session.Sequence = -1L
    $arguments = @('--test-dir', ('"' + $folder + '"'), '--target-pid', $sleepers[0].Id)
    if ($WithShift) { $arguments += '--test-shift' }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $session.Core = Start-Process -FilePath $Exe -ArgumentList $arguments -WorkingDirectory $folder `
        -WindowStyle Hidden -PassThru
    $null = $session.Core.SafeHandle
    Wait-TestMode 'work'
    $timer.Elapsed.TotalMilliseconds
}

function Send-TestMessage([int]$Message, [int]$Command, [int]$Data = 0) {
    if ($WithShift -and $Message -eq $wmHotkey) { $Data = $Data -bor 4 }
    if ($session.Core.HasExited) { throw 'Test instance exited before dispatch.' }
    [ShiftSmoke.Window]::Post($session.Hwnd, $session.Core.Id, $Message, $Command, $Data)
}

function Invoke-TestTransition([string]$Mode, [int]$Message, [int]$Command, [int]$Data = 0) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    Send-TestMessage $Message $Command $Data
    Wait-TestMode $Mode
    $timer.Elapsed.TotalMilliseconds
}

function Close-TestCore([int]$Message, [int]$Command) {
    Send-TestMessage $Message $Command
    if (!$session.Core.WaitForExit(10000)) { throw "Timeout on exit via message $Message." }
    if ($session.Core.ExitCode -ne 0) { throw "Exit code $($session.Core.ExitCode)." }
    Assert-TestPriorities 'work'
    if (Test-Path -LiteralPath (Join-Path $folder 'recovery.json')) {
        throw 'Journal left behind after clean shutdown.'
    }
    $session.Core.Dispose()
    $session.Core = $null
}

function Stop-TestChild([Diagnostics.Process]$Child) {
    # Only objects retained from our own Start-Process calls. No name/PID lookup or tree kill.
    try {
        if (!$Child.HasExited) {
            $Child.Kill()
            if (!$Child.WaitForExit(5000)) { throw "Timeout stopping test child $($Child.Id)." }
        }
    } finally {
        $Child.Dispose()
    }
}

function Get-TestLatency([double[]]$Samples) {
    $sorted = @($Samples | Sort-Object)
    $n = $sorted.Count
    $left = [int][Math]::Floor(($n - 1) / 2)
    $right = [int][Math]::Floor($n / 2)
    $rank = [int][Math]::Ceiling(0.95 * $n) - 1
    [ordered]@{
        count = $n
        median_ms = [Math]::Round(($sorted[$left] + $sorted[$right]) / 2, 3)
        p95_ms = [Math]::Round($sorted[$rank], 3)
    }
}

try {
    $shell = Join-Path $env:SystemRoot 'System32/WindowsPowerShell/v1.0/powershell.exe'
    foreach ($index in 1..2) {
        $child = Start-Process -FilePath $shell -ArgumentList @(
            '-NoLogo', '-NoProfile', '-NonInteractive', '-Command', 'Start-Sleep -Seconds 900'
        ) -WindowStyle Hidden -PassThru
        $sleepers.Add($child)
        $null = $child.SafeHandle
        $child.PriorityClass = [Diagnostics.ProcessPriorityClass]::Normal
    }
    Assert-TestPriorities 'work'
    $firstLaunch = Start-TestCore

    # A second instance must quit without replacing our snapshot or taking the lock.
    $second = Start-Process -FilePath $Exe -ArgumentList @('--test-dir', ('"' + $folder + '"')) `
        -WorkingDirectory $folder -WindowStyle Hidden -PassThru
    try {
        if (!$second.WaitForExit(5000) -or $second.ExitCode -ne 1) {
            throw 'Second core did not reject the occupied directory.'
        }
        $snapshot = [IO.File]::ReadAllText((Join-Path $folder 'ready.json')) | ConvertFrom-Json
        if ($snapshot.pid -ne $session.Core.Id) { throw 'First core lost its snapshot.' }
    } finally {
        Stop-TestChild $second
    }

    # Exercise tray command routing, including no-op requests and a toggle in each direction.
    $null = Invoke-TestTransition 'game' $wmCommand 102
    $null = Invoke-TestTransition 'game' $wmCommand 102
    $null = Invoke-TestTransition 'work' $wmCommand 101
    $null = Invoke-TestTransition 'work' $wmCommand 101
    $null = Invoke-TestTransition 'game' $wmCommand 103
    $null = Invoke-TestTransition 'work' $wmCommand 103
    $null = Invoke-TestTransition 'game' $wmHotkey 3 ((0x7A -shl 16) -bor 3)
    $null = Invoke-TestTransition 'work' $wmHotkey 2 ((0x78 -shl 16) -bor 3)

    $gameSamples = [Collections.Generic.List[double]]::new()
    $workSamples = [Collections.Generic.List[double]]::new()
    for ($i = 0; $i -lt $Cycles; $i++) {
        $gameSamples.Add((Invoke-TestTransition 'game' $wmHotkey 1 $hotkeyData))
        $workSamples.Add((Invoke-TestTransition 'work' $wmHotkey 1 $hotkeyData))
    }

    $null = Invoke-TestTransition 'game' $wmCommand 102
    Close-TestCore $wmCommand 104
    $null = Start-TestCore
    $null = Invoke-TestTransition 'game' $wmCommand 102
    Close-TestCore $wmClose 0

    # Simulate a crash of this isolated core, preserving its journal and both sleepers.
    $null = Start-TestCore
    $null = Invoke-TestTransition 'game' $wmCommand 102
    Stop-TestChild $session.Core
    $session.Core = $null
    Assert-TestPriorities 'game'
    $recovery = Start-TestCore
    $null = Invoke-TestTransition 'demo' $wmCommand 105
    $null = Invoke-TestTransition 'game' $wmHotkey 1 $hotkeyData
    $null = Invoke-TestTransition 'work' $wmHotkey 1 $hotkeyData
    Close-TestCore $wmCommand 104
    if (!$session.Demo.WaitForExit(5000)) { throw 'Demo child still running after exit.' }

    $summary = [ordered]@{
        result = 'pass'
        test_shift = $WithShift.IsPresent
        finished_utc = [DateTimeOffset]::UtcNow.ToString('o')
        exe = $Exe
        sha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
        test_dir = $folder
        profile = '1 of 2 identical sleepers, Normal -> BelowNormal -> Normal'
        timing = 'Synthetic WM_HOTKEY to response file and OS priorities, including polling'
        first_launch_ms = [Math]::Round($firstLaunch, 3)
        game = Get-TestLatency $gameSamples.ToArray()
        work = Get-TestLatency $workSamples.ToArray()
        game_samples_ms = $gameSamples.ToArray()
        work_samples_ms = $workSamples.ToArray()
        recovery_launch_ms = [Math]::Round($recovery, 3)
        errors = 0
        timeouts = 0
    } | ConvertTo-Json -Depth 3
    $summary | Set-Content -LiteralPath (Join-Path $folder 'summary.json') -Encoding utf8
    Write-Output $summary
} finally {
    try {
        if ($null -ne $session.Core) {
            try {
                if (!$session.Core.HasExited -and $session.Hwnd) {
                    Send-TestMessage $wmClose 0
                    $null = $session.Core.WaitForExit(2000)
                }
            } finally {
                Stop-TestChild $session.Core
            }
        }
    } finally {
        if ($null -ne $session.Demo) { $session.Demo.Dispose() }
        foreach ($child in $sleepers) {
            try { Stop-TestChild $child } catch { Write-Warning $_.Exception.Message }
        }
    }
}
