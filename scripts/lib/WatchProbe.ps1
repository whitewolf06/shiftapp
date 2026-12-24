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
    # Exclude the initial inventory from the steady-state measurement.
    [Threading.Thread]::Sleep(3000)
    $core.Refresh()
    $cpu = $core.TotalProcessorTime
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $peak = $core.WorkingSet64
    for ($i = 0; $i -lt $WatchSeconds; $i++) {
        [Threading.Thread]::Sleep(1000)
        $core.Refresh()
        $peak = [Math]::Max($peak, $core.WorkingSet64)
    }
    $cost = ($core.TotalProcessorTime - $cpu).TotalMilliseconds * 100 / $timer.ElapsedMilliseconds / [Environment]::ProcessorCount
    $watchTime = $timer.Elapsed.TotalSeconds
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
    # Node 22 and newer can run the test file in the retained, verifiable process.
    $helpText = (& $node --help) -join [Environment]::NewLine
    $isolation = [regex]::Match($helpText, '--(?:experimental-)?test-isolation(?==)').Value
    if ($isolation) {
        Start-FixtureNode $project 'после игры' Normal 'worker.test.cjs' "$isolation=none"
    } else {
        Start-FixtureNode $project 'после игры' Normal 'vitest.mjs'
    }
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
        next_game_runner = if ($isolation) { 'node --test' } else { 'vitest fixture' }
        watch_seconds = [Math]::Round($watchTime, 2)
        watch_cpu_pct = [Math]::Round($cost, 4)
        watch_max_ws_bytes = $peak
        control_project = 'unchanged'
        control_server = 'unchanged'
        crash_recovery = 'pass'
    }
}
