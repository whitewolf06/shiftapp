# Called by smoke-projects only, after both fixture projects have been selected.
function Wait-ObservedPriority([Diagnostics.Process]$Child, [string]$Priority) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        $Child.Refresh()
        if ($Child.HasExited) { throw "Fixture $($Child.Id) exited early." }
        if ($Child.PriorityClass -eq $Priority) { return $timer.ElapsedMilliseconds }
        [Threading.Thread]::Sleep(20)
    } while ($timer.ElapsedMilliseconds -lt 10000)
    throw "PID $($Child.Id) still $($Child.PriorityClass), expected $Priority"
}

function Test-ProjectWatch {
    $null = Invoke-ProjectToggle 'game'
    $core = $session.Core
    $core.Refresh()
    $cpu = $core.TotalProcessorTime
    $timer = [Diagnostics.Stopwatch]::StartNew()
    [Threading.Thread]::Sleep(5000)
    $core.Refresh()
    $cost = ($core.TotalProcessorTime - $cpu).TotalMilliseconds * 100 / $timer.ElapsedMilliseconds / [Environment]::ProcessorCount
    $memory = $core.WorkingSet64
    Start-FixtureNode $other 'worker' Normal 'vitest.mjs'
    $otherTask = $nodes[-1]
    Start-FixtureNode $project 'server' Normal
    $server = $nodes[-1]
    $started = [Diagnostics.Stopwatch]::StartNew()
    Start-FixtureNode $project 'новая сборка' AboveNormal 'vitest.mjs'
    $runner = $nodes[-1]
    $null = Wait-ObservedPriority $runner BelowNormal
    $elapsed = $started.ElapsedMilliseconds
    $null = Wait-ObservedPriority $otherTask Normal
    $null = Wait-ObservedPriority $server Normal
    Assert-FixturePriorities 'game'
    $runner.PriorityClass = 'Normal'
    [Threading.Thread]::Sleep(1350)
    $null = Wait-ObservedPriority $runner Normal
    # Restore our fixture to its requested value so a normal exit has no warning.
    $runner.PriorityClass = 'BelowNormal'
    $null = Invoke-ProjectToggle 'work'
    $null = Wait-ObservedPriority $runner AboveNormal
    Start-FixtureNode $project 'после игры' Normal 'vitest.mjs'
    $later = $nodes[-1]
    [Threading.Thread]::Sleep(950)
    $null = Wait-ObservedPriority $later Normal
    $null = Invoke-ProjectToggle 'game'
    $null = Wait-ObservedPriority $later BelowNormal
    $null = Wait-ObservedPriority $runner BelowNormal
    Stop-FixtureChild $core
    $session.Core = $null
    $null = Start-ProjectCore -Recovery
    $null = Wait-ObservedPriority $later Normal
    $null = Wait-ObservedPriority $runner AboveNormal
    $null = Wait-ObservedPriority $otherTask Normal
    $null = Wait-ObservedPriority $server Normal
    Close-ProjectCore
    [ordered]@{
        observed_ms = $elapsed
        watch_cpu_5s_pct = [Math]::Round($cost, 4)
        watch_ws_bytes = $memory
        control_project = 'unchanged'
        control_server = 'unchanged'
        crash_recovery = 'pass'
    }
}
