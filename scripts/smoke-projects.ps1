#requires -Version 7.0
[CmdletBinding()]
param(
    [switch]$WithShift,
    [string]$Exe = (Join-Path $PSScriptRoot '../target/release/shift-core.exe'),
    [ValidateRange(1, 1000)][int]$Cycles = 20,
    [ValidateRange(5, 300)][int]$WatchSeconds = 5
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'This smoke test needs Windows.' }
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$node = (Get-Command node.exe -CommandType Application | Select-Object -First 1).Source
$root = Split-Path -Parent $PSScriptRoot
$folder = Join-Path $root ('target/smoke-projects/' + [Guid]::NewGuid().ToString('N'))
$state = Join-Path $folder 'state'
$inventory = Join-Path $folder 'inventory.json'
$project = [IO.Path]::GetFullPath((Join-Path $folder 'первая копия/Тестовый проект'))
$other = [IO.Path]::GetFullPath((Join-Path $folder 'вторая копия/Тестовый проект'))
$nodes = [Collections.Generic.List[Diagnostics.Process]]::new()
$session = @{ Core = $null; Hwnd = 0L; Sequence = -1L; Recovery = $false }

if (-not ('ShiftProjects.Window' -as [type])) {
    Add-Type -Namespace ShiftProjects -Name Window -MemberDefinition @'
        [System.Runtime.InteropServices.DllImport("user32.dll")]
        public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint owner);
        [System.Runtime.InteropServices.DllImport("user32.dll", ExactSpelling=true)]
        public static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp);
'@
}

. (Join-Path $PSScriptRoot 'lib/WatchProbe.ps1')

function Start-FixtureNode([string]$ProjectRoot, [string]$Subdir, [string]$Priority, [string]$FileName = 'worker.cjs', [string]$Isolation = '') {
    $dir = Join-Path $ProjectRoot $Subdir
    $null = [IO.Directory]::CreateDirectory($dir)
    $scriptPath = Join-Path $dir $FileName
    [IO.File]::WriteAllText($scriptPath, @'
import('node:fs').then(fs => fs.writeFileSync('started', String(process.pid)));
setTimeout(() => process.exit(0), 900000);
'@)
    $info = [Diagnostics.ProcessStartInfo]::new($node)
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.WorkingDirectory = $dir
    if ($Isolation) {
        # Run the built-in test runner in one process, without detached test children.
        $info.ArgumentList.Add('--test')
        $info.ArgumentList.Add($Isolation)
    }
    $info.ArgumentList.Add($scriptPath)
    $null = $info.Environment.Remove('NODE_OPTIONS')
    $null = $info.Environment.Remove('NODE_PATH')
    $child = [Diagnostics.Process]::Start($info)
    $nodes.Add($child)
    $null = $child.SafeHandle
    $child.PriorityClass = [Diagnostics.ProcessPriorityClass]$Priority
    $marker = Join-Path $dir 'started'
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while (![IO.File]::Exists($marker)) {
        if ($child.HasExited) { throw "Fixture exited at startup in $dir." }
        if ($timer.ElapsedMilliseconds -gt 10000) { throw "Fixture startup timed out in $dir." }
        [Threading.Thread]::Sleep(10)
    }
}

function Assert-FixturePriorities([string]$Mode) {
    $expected = if ($Mode -eq 'game') { 'BelowNormal', 'BelowNormal', 'Normal' }
                else { 'Normal', 'AboveNormal', 'Normal' }
    for ($i = 0; $i -lt 3; $i++) {
        $child = $nodes[$i]
        $child.Refresh()
        if ($child.HasExited) { throw "Fixture PID $($child.Id) exited early." }
        if ($child.PriorityClass -ne $expected[$i]) {
            throw "PID $($child.Id) in $Mode expected $($expected[$i]), got $($child.PriorityClass)."
        }
    }
}

function Assert-Targets($Ids) {
    if ($null -eq $Ids -or $Ids.Count -ne 2 -or $Ids -notcontains $nodes[0].Id -or $Ids -notcontains $nodes[1].Id) {
        throw "Expected exactly $($nodes[0].Id) and $($nodes[1].Id), got [$Ids]."
    }
}

function Assert-Inventory {
    $groups = ConvertFrom-Json -NoEnumerate -InputObject ([IO.File]::ReadAllText($inventory))
    if ($groups -isnot [array] -or $groups.Count -ne 1) { throw 'Expected only the selected group.' }
    $group = $groups[0]
    if (!$group.name -or !$group.root -or [IO.Path]::GetFullPath($group.root.Replace('\\?\', '')) -ne $project) {
        throw "Unexpected project root [$($group.root)]."
    }
    Assert-Targets $group.members.pid
    foreach ($item in @($group) + $group.members) {
        if ($item.working_set -le 0 -or $item.private_bytes -le 0) { throw 'Missing memory readings.' }
        $cpu = $item.cpu_percent
        if ($cpu -isnot [ValueType] -or $cpu -is [bool] -or $cpu -lt 0 -or $cpu -gt 100 -or [double]::IsNaN($cpu)) {
            throw "Invalid CPU percentage [$cpu]."
        }
    }
    foreach ($member in $group.members) {
        $child = if ($member.pid -eq $nodes[0].Id) { $nodes[0] } else { $nodes[1] }
        if (!$member.eligible -or $member.name -notin 'node.exe', 'node' -or
            $member.parent_pid -ne $PID -or $member.creation -ne $child.StartTime.ToFileTimeUtc()) {
            throw "Unexpected identity or eligibility for PID $($member.pid)."
        }
    }
    $a, $b = $group.members
    if ($group.working_set -ne ($a.working_set + $b.working_set) -or
        $group.private_bytes -ne ($a.private_bytes + $b.private_bytes) -or
        [Math]::Abs($group.cpu_percent - $a.cpu_percent - $b.cpu_percent) -gt 0.01) {
        throw 'Group CPU or memory totals do not match both members.'
    }
}

function Wait-ProjectMode([string]$Mode) {
    $next = $session.Sequence + 1
    $name = if ($next -eq 0) { 'ready.json' } else { "reply-$($session.Core.Id)-$next.json" }
    $path = Join-Path $state $name
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.ElapsedMilliseconds -lt 15000) {
        if ($session.Core.HasExited) { throw "Core exited with code $($session.Core.ExitCode) before $Mode." }
        $snapshot = $null
        try {
            if ([IO.File]::Exists($path)) {
                $snapshot = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($path))
            }
        } catch [IO.FileNotFoundException] { }
        if ($null -ne $snapshot -and $snapshot.pid -eq $session.Core.Id -and $snapshot.sequence -eq $next) {
            $session.Hwnd = [long]$snapshot.hwnd
            $session.Sequence = $next
            if ($snapshot.error) { throw "Core reported $($snapshot.error)" }
            if (!$snapshot.tray -or $snapshot.keys.Count -ne 3 -or $snapshot.keys -contains $false) {
                throw 'Tray or hotkeys not registered.'
            }
            if (!$session.Recovery) { Assert-Targets $snapshot.targets }
            elseif ($snapshot.targets.Count -ne 0) { throw 'Recovery reselected an old group.' }
            if ($snapshot.test_shift -ne $WithShift.IsPresent) { throw 'Wrong modifier set.' }
            $pending = if ($Mode -eq 'game') { 2 } else { 0 }
            if ($snapshot.mode -cne $Mode -or $snapshot.pending_count -ne $pending) {
                throw "Expected $Mode/$pending, got $($snapshot.mode)/$($snapshot.pending_count)."
            }
            Assert-FixturePriorities $Mode
            return
        }
        [Threading.Thread]::Sleep(2)
    }
    throw "Timed out waiting for $Mode in $path."
}

function Start-ProjectCore([switch]$Recovery, [switch]$InventoryDump) {
    $session.Hwnd = 0L
    $session.Sequence = -1L
    $session.Recovery = $Recovery.IsPresent
    $arguments = @('--test-dir', ('"' + $state + '"'))
    if ($WithShift) { $arguments += '--test-shift' }
    if (!$Recovery) { $arguments += @('--target-project', ('"' + $project + '"')) }
    if ($InventoryDump) { $arguments += @('--inventory', ('"' + $inventory + '"')) }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $session.Core = Start-Process -FilePath $Exe -ArgumentList $arguments -WorkingDirectory $state -WindowStyle Hidden -PassThru
    $null = $session.Core.SafeHandle
    Wait-ProjectMode 'work'
    $timer.Elapsed.TotalMilliseconds
}

function Send-ProjectMessage([int]$Message, [int]$Key = 0, [int]$Data = 0) {
    if ($WithShift -and $Message -eq 0x312) { $Data = $Data -bor 4 }
    [uint32]$owner = 0
    $window = [IntPtr]::new($session.Hwnd)
    if ($session.Core.HasExited -or !$session.Hwnd -or
        ![ShiftProjects.Window]::GetWindowThreadProcessId($window, [ref]$owner) -or $owner -ne $session.Core.Id) {
        throw 'Window is not owned by the live test core.'
    }
    if (![ShiftProjects.Window]::PostMessageW($window, $Message, [IntPtr]$Key, [IntPtr]$Data)) {
        throw 'Cannot post to the test window.'
    }
}

function Invoke-ProjectToggle([string]$Mode) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    Send-ProjectMessage 0x312 1 ((0x79 -shl 16) -bor 3)
    Wait-ProjectMode $Mode
    $timer.Elapsed.TotalMilliseconds
}

function Close-ProjectCore {
    Send-ProjectMessage 0x10
    if (!$session.Core.WaitForExit(10000) -or $session.Core.ExitCode -ne 0) { throw 'Core failed to exit.' }
    $session.Core.Dispose()
    $session.Core = $null
    Assert-FixturePriorities 'work'
    if ([IO.File]::Exists((Join-Path $state 'recovery.json'))) { throw 'Recovery journal still exists.' }
}

function Stop-FixtureChild([Diagnostics.Process]$Child) {
    # Only handles retained at launch. Never use process names, PID lookup or tree termination.
    try {
        if (!$Child.HasExited) {
            $Child.Kill()
            if (!$Child.WaitForExit(5000)) { throw "Timeout stopping PID $($Child.Id)." }
        }
    } finally {
        $Child.Dispose()
    }
}

function Get-ProjectLatency([double[]]$Samples) {
    $sorted = @($Samples | Sort-Object)
    $n = $sorted.Count
    $left = [int][Math]::Floor(($n - 1) / 2)
    $right = [int][Math]::Floor($n / 2)
    $rank = [int][Math]::Ceiling(0.95 * $n) - 1
    [ordered]@{
        count = $n
        median_ms = [Math]::Round(($sorted[$left] + $sorted[$right]) / 2, 3)
        p95_ms = [Math]::Round($sorted[$rank], 3)
        samples_ms = $Samples
    }
}

try {
    $null = [IO.Directory]::CreateDirectory($state)
    foreach ($dir in $project, $other) {
        $null = [IO.Directory]::CreateDirectory((Join-Path $dir '.git'))
        [IO.File]::WriteAllText((Join-Path $dir 'package.json'), '{"name":"shift-fixture","private":true}')
    }
    Start-FixtureNode $project 'первый процесс' Normal
    Start-FixtureNode $project 'второй процесс' AboveNormal
    Start-FixtureNode $other 'первый процесс' Normal
    Assert-FixturePriorities 'work'
    $launch = Start-ProjectCore -InventoryDump
    Assert-Inventory
    $game = [Collections.Generic.List[double]]::new()
    $work = [Collections.Generic.List[double]]::new()
    for ($i = 0; $i -lt $Cycles; $i++) {
        $game.Add((Invoke-ProjectToggle 'game'))
        $work.Add((Invoke-ProjectToggle 'work'))
    }

    # WM_CLOSE while active must restore both distinct priorities.
    $null = Invoke-ProjectToggle 'game'
    Close-ProjectCore
    $null = Start-ProjectCore
    $null = Invoke-ProjectToggle 'game'
    Stop-FixtureChild $session.Core
    $session.Core = $null
    Assert-FixturePriorities 'game'
    # No target arguments on restart. Recovery must operate solely from the journal.
    $recovery = Start-ProjectCore -Recovery
    Close-ProjectCore

    $null = Start-ProjectCore
    $watch = Test-ProjectWatch
    $summary = [ordered]@{
        watch = $watch
        result = 'pass'
        test_shift = $WithShift.IsPresent
        finished_utc = [DateTimeOffset]::UtcNow.ToString('o')
        exe = $Exe
        sha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
        test_dir = $state
        inventory = $inventory
        target_pids = @($nodes[0].Id, $nodes[1].Id)
        control_pid = $nodes[2].Id
        profile = 'Two nodes Normal/AboveNormal to BelowNormal. Same-name project remains Normal.'
        timing = 'Synthetic WM_HOTKEY through acknowledgement, polling and OS priority checks'
        first_launch_ms = [Math]::Round($launch, 3)
        game = Get-ProjectLatency $game.ToArray()
        work = Get-ProjectLatency $work.ToArray()
        recovery_launch_ms = [Math]::Round($recovery, 3)
        errors = 0
        timeouts = 0
    } | ConvertTo-Json -Depth 4
    $summary | Set-Content -LiteralPath (Join-Path $folder 'summary.json') -Encoding utf8
    Write-Output $summary
} finally {
    try {
        if ($null -ne $session.Core) {
            try {
                if (!$session.Core.HasExited -and $session.Hwnd) {
                    Send-ProjectMessage 0x10
                    $null = $session.Core.WaitForExit(2000)
                }
            } finally {
                Stop-FixtureChild $session.Core
            }
        }
    } finally {
        foreach ($child in $nodes) {
            try { Stop-FixtureChild $child } catch { Write-Warning $_.Exception.Message }
        }
    }
}
