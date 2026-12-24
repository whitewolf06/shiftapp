# SystemExecutionState is machine-wide. Other apps can legitimately mask a transition.
if (-not ('ShiftSleepProbe' -as [type])) {
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ShiftSleepProbe {
    [DllImport("powrprof.dll")]
    private static extern int CallNtPowerInformation(int level, IntPtr input, int inSize, out uint state, int outSize);
    public static uint State() {
        uint bits;
        int status = CallNtPowerInformation(16, IntPtr.Zero, 0, out bits, 4);
        if (status != 0) throw new InvalidOperationException(status.ToString("X"));
        return bits;
    }
}
'@
}

function Test-ShiftAwake([int]$Minutes) {
    $trace = [Collections.Generic.List[object]]::new()
    $file = Join-Path $dir 'awake.json'
    function Save-ShiftPower([string]$Step, [bool]$Required) {
        Start-Sleep -Milliseconds 350
        $flags = [ShiftSleepProbe]::State()
        $trace.Add([ordered]@{at=Get-Date -Format o;step=$Step;flags=$flags})
        $trace | ConvertTo-Json | Set-Content -LiteralPath $file
        if ($Required -and !($flags -band 1)) {throw "Windows did not report ES_SYSTEM_REQUIRED at $Step"}
    }

    if ((Invoke-ShiftTool 'get_status' @{}).awake.active) {throw 'Test instance should start without a timer'}
    Save-ShiftPower 'baseline' $false
    $set = Invoke-ShiftTool 'keep_awake' @{action='start';minutes=180}
    if ([Math]::Abs($set.awake.remaining_seconds - 10800) -gt 2) {throw 'Wrong three-hour duration'}
    Save-ShiftPower 'start' $true
    $more = Invoke-ShiftTool 'keep_awake' @{action='extend';minutes=60}
    if ([Math]::Abs($more.awake.remaining_seconds - 14400) -gt 3) {throw 'Extension did not add to deadline'}
    Save-ShiftPower 'extended' $true
    $stop = Invoke-ShiftTool 'keep_awake' @{action='stop'}
    if ($stop.awake.active) {throw 'Cancel failed'}
    Save-ShiftPower 'cancel' $false
    $local = (Get-Date).AddHours(1).ToString('HH:mm')
    $at = Invoke-ShiftTool 'keep_awake' @{action='until';time=$local}
    if ($at.awake.until_local -ne $local) {throw 'Wrong local time'}
    $forever = Invoke-ShiftTool 'keep_awake' @{action='indefinite'}
    if (!$forever.awake.active -or $null -ne $forever.awake.remaining_seconds) {throw 'No indefinite request'}
    Save-ShiftPower 'indefinite' $true
    if (!('ShiftTrayBench.Probe' -as [type])) {
        Add-Type -LiteralPath (Join-Path $PSScriptRoot 'TrayProbe.cs')
    }
    $probe = [ShiftTrayBench.Probe]::new($initial.hwnd,$initial.popup_hwnd,$core.Id)
    $null = $probe.Open()
    $probe.Click(130,351)
    $probe.Click(176,179)
    Start-Sleep -Milliseconds 300
    $shared = (Invoke-ShiftTool 'get_status' @{}).awake
    if ([Math]::Abs($shared.remaining_seconds - 10800) -gt 3) {throw 'Tray start invisible to MCP'}
    $null = Invoke-ShiftTool 'keep_awake' @{action='stop'}
    Start-Sleep -Milliseconds 850
    $probe.Click(55,179)
    Start-Sleep -Milliseconds 300
    $shared = (Invoke-ShiftTool 'get_status' @{}).awake
    if ([Math]::Abs($shared.remaining_seconds - 3600) -gt 3) {throw 'Open tray did not reflect MCP cancellation'}
    $probe.Click(30,30)
    $probe.Close()
    $null = Invoke-ShiftTool 'keep_awake' @{action='start';minutes=$Minutes}
    $peer.StandardInput.Close()
    if (!$peer.WaitForExit(3000)) {throw 'Adapter did not exit'}
    Save-ShiftPower 'client closed' $true
    $core.Refresh()
    $initialCpu = $core.TotalProcessorTime.TotalMilliseconds
    $idleClock = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds ($Minutes * 60 - 15)
    $core.Refresh()
    $cpu = ($core.TotalProcessorTime.TotalMilliseconds - $initialCpu) * 100 / $idleClock.Elapsed.TotalMilliseconds / [Environment]::ProcessorCount
    $ws = $core.WorkingSet64 / 1MB
    Save-ShiftPower 'before expiry' $true
    Start-Sleep -Seconds 19
    if ($core.HasExited) {throw 'Test core exited'}
    Save-ShiftPower 'expired' $false
    $null = $probe.Open()
    $probe.Click(130,351)
    $probe.Click(135,355)
    Save-ShiftPower 'tray only' $true
    $probe.Exit()
    if (!$core.WaitForExit(5000)) {throw 'Tray did not exit'}
    Save-ShiftPower 'exit' $false
    $clear = @($trace | Where-Object { $_.step -in 'baseline','cancel','expired','exit' -and ($_.flags -band 1) })
    if ($clear.Count) {Write-Warning 'Another request or a leak may mask cancellation. Repeat on an idle PC.'}
    [ordered]@{minutes=$Minutes;observable=(!$clear.Count);cpu_percent=$cpu;end_ws_mib=$ws;trace=$trace;file=$file} | ConvertTo-Json -Depth 4
}
