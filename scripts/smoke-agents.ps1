#requires -Version 7.0
[CmdletBinding()]
param(
    [string]$Exe=(Join-Path $PSScriptRoot '../target/release/shift-core.exe'),
    [string]$ClientExe,
    [switch]$CheckRecovery,
    [ValidateRange(0,10)][int]$AwakeMinutes=0
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$exePath=(Resolve-Path -LiteralPath $Exe).ProviderPath
$adapter=Join-Path (Split-Path -Parent $exePath) 'shift-mcp.exe'
$client=if($ClientExe){(Resolve-Path -LiteralPath $ClientExe).ProviderPath}else{$adapter}
$dir=Join-Path $PSScriptRoot ('../target/agents-smoke/'+[Guid]::NewGuid().ToString('N'))
$dir=[IO.Directory]::CreateDirectory($dir).FullName
$settings=Join-Path $dir 'agents-v1.json'
[IO.File]::WriteAllText($settings,'{"enabled":true,"log":"off"}')
# Previous session ended during a disk incident. Use only the disposable data directory.
$history = '[{"at_ms":1000,"end_ms":null,"cause":"disk","game":true,"limited":1,"failed":0,"outcome":"active","sample":{"cpu":33,"free_mib":4608,"disk":{"busy":98,"queue":3.2,"read_ms":61,"write_ms":22}}}]'
[IO.File]::WriteAllText((Join-Path $dir 'guard-v1.json'),$history)
if (-not ('ShiftAgentSmoke.Native' -as [type])) {
    Add-Type -Namespace ShiftAgentSmoke -Name Native -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
[System.Runtime.InteropServices.DllImport("user32.dll", EntryPoint="FindWindowExW", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string title);
[System.Runtime.InteropServices.DllImport("user32.dll", ExactSpelling=true)]
public static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp);
'@
}
function Wait-CoreFile([string]$Name) {
    $p=Join-Path $dir $Name
    $timer=[Diagnostics.Stopwatch]::StartNew()
    while(!$core.HasExited -and $timer.Elapsed.TotalSeconds -lt 10) {
        if ([IO.File]::Exists($p)) {return ([IO.File]::ReadAllText($p) | ConvertFrom-Json)}
        Start-Sleep -Milliseconds 20
    }
    throw "Missing $Name"
}
function Send-Mode([int]$Code, [int]$Message = 0x111) {
    $owner=0U
    if ($core.HasExited -or ![ShiftAgentSmoke.Native]::GetWindowThreadProcessId($window,[ref]$owner) -or
        $owner -ne $core.Id -or ![ShiftAgentSmoke.Native]::PostMessageW($window,$Message,$Code,0)) {
        throw 'Refusing to control a different window'
    }
}
function Wait-ReliefDialog {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    while(!$core.HasExited -and $timer.Elapsed.TotalSeconds -lt 5) {
        $dialog=[IntPtr]::Zero
        do {
            $dialog=[ShiftAgentSmoke.Native]::FindWindowExW([IntPtr]::Zero,$dialog,"ShiftApp.Relief",$null)
            $owner=0U
            if($dialog -ne [IntPtr]::Zero -and [ShiftAgentSmoke.Native]::GetWindowThreadProcessId($dialog,[ref]$owner) -and $owner -eq $core.Id) {return $dialog}
        } while ($dialog -ne [IntPtr]::Zero)
        Start-Sleep -Milliseconds 30
    }
    throw "Test relief dialog did not open"
}
function Invoke-ShiftTool([string]$Tool,$Payload) {
    $rpc=@{jsonrpc='2.0';id=2;method='tools/call';params=@{name=$Tool;arguments=$Payload}}
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $peer.StandardInput.WriteLine(($rpc|ConvertTo-Json -Depth 8 -Compress))
    $line=$peer.StandardOutput.ReadLineAsync().WaitAsync([TimeSpan]::FromSeconds(8)).GetAwaiter().GetResult()
    $timer.Stop()
    $latency.Add([math]::Round($timer.Elapsed.TotalMilliseconds,1))
    $response=($line|ConvertFrom-Json).result
    if($response.isError){throw $line}
    return $response.structuredContent
}
$core=$peer=$null
$window=[IntPtr]::Zero
$latency=[Collections.Generic.List[double]]::new()
try {
    $core=Start-Process -WindowStyle Hidden -PassThru -FilePath $exePath -WorkingDirectory $dir -ArgumentList @('--test-dir',('"'+$dir+'"'),'--test-shift')
    $initial=Wait-CoreFile 'ready.json'
    if($initial.pid -ne $core.Id -or $initial.mode -ne 'work' -or $initial.error){throw 'Unexpected test core'}
    $window=[IntPtr][long]$initial.hwnd
    $info=[Diagnostics.ProcessStartInfo]::new($client)
    $info.UseShellExecute=$false
    $info.CreateNoWindow=$true
    $info.RedirectStandardInput=$true
    $info.RedirectStandardOutput=$true
    foreach($arg in @('--test-dir',$dir,'--ensure-skill')){$info.ArgumentList.Add($arg)}
    $peer=[Diagnostics.Process]::Start($info)
    $peer.StandardInput.WriteLine('{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"smoke","version":"1"}}}')
    $init=$peer.StandardOutput.ReadLineAsync().WaitAsync([TimeSpan]::FromSeconds(8)).GetAwaiter().GetResult() | ConvertFrom-Json
    if($init.result.serverInfo.name -ne 'shiftapp'){throw 'Bad handshake'}
    $peer.StandardInput.WriteLine('{"jsonrpc":"2.0","method":"notifications/initialized"}')
    if ($AwakeMinutes) {
        . (Join-Path $PSScriptRoot 'lib/awake.ps1')
        Test-ShiftAwake $AwakeMinutes
        return
    }
    $payload=@{operation='build';workers=1;ram_mib=128;job='example';project='demo'}
    $a=Invoke-ShiftTool 'request_resources' $payload
    if($a.mode -ne 'work' -or $a.decision -ne 'allow'){throw "Check headroom: $($a.reason)"}
    if($a.ticket -notmatch '^[a-f0-9]{32}$' -or $a.runner -ne $adapter -or $a.launch -notmatch '--run'){throw 'Missing local runner'}
    # A harmless process using the already isolated skill installation.
    & $adapter --test-dir $dir --run $a.ticket '--' $adapter --test-dir $dir --install-skill *> $null
    if($LASTEXITCODE){throw 'Managed launch failed'}
    $end=Invoke-ShiftTool 'release_resources' @{job='example'}
    if(!$end.released){throw 'Unreleased reservation'}
    Send-Mode 102
    if((Wait-CoreFile "reply-$($core.Id)-1.json").mode -ne 'game'){throw 'Not in game'}
    $b=Invoke-ShiftTool 'request_resources' $payload
    if($b.decision -ne 'defer' -or $b.reason -ne 'game'){throw 'Should defer'}
    Send-Mode 101
    if((Wait-CoreFile "reply-$($core.Id)-2.json").mode -ne 'work'){throw 'Not in work'}
    $c=Invoke-ShiftTool 'request_resources' $payload
    if($c.decision -ne 'allow'){throw 'Should be admitted again'}
    $end=Invoke-ShiftTool 'release_resources' @{job='example'}
    if(!$end.released -or (Test-Path -LiteralPath (Join-Path $dir 'agents'))){throw 'Log or release error'}
    if(!(Test-Path -LiteralPath (Join-Path $dir 'test-home/.agents/skills/shiftapp/SKILL.md'))){throw 'No skill'}
    $peer.Refresh()
    $ms=$peer.TotalProcessorTime.TotalMilliseconds
    $core.Refresh()
    $idle=$core.TotalProcessorTime.TotalMilliseconds
    Start-Sleep -Seconds 5
    $peer.Refresh()
    $core.Refresh()
    $coreMs=$core.TotalProcessorTime.TotalMilliseconds-$idle
    $peerMs=$peer.TotalProcessorTime.TotalMilliseconds-$ms
    $guard=(Invoke-ShiftTool 'get_status' @{}).guard
    $prior=@($guard.incidents|Where-Object { $_.at_ms -eq 1000 })
    if($guard.log_error -or $prior.Count -ne 1 -or $prior[0].outcome -ne 'interrupted' -or $prior[0].stage -ne 'limited' -or
       $prior[0].sample.disk.read_ms -ne 61 -or $null -eq $guard.sample.free_mib){throw 'MCP incident or measurement missing'}
    Send-Mode 5 0x312
    $dialog=Wait-ReliefDialog
    $beforeChoice=(Invoke-ShiftTool 'get_status' @{}).guard
    if($beforeChoice.active -eq 'manual'){throw 'Hotkey activated manual relief before confirmation'}
    if(![ShiftAgentSmoke.Native]::PostMessageW($dialog,0x111,31,0)){throw 'Could not confirm test reset'}
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do {
        $active=(Invoke-ShiftTool 'get_status' @{}).guard.active
        if($active -eq 'manual'){break}
        Start-Sleep -Milliseconds 30
    } while($timer.Elapsed.TotalSeconds -lt 3)
    $manual=Invoke-ShiftTool 'request_resources' @{project='fixture';job='manual-test';operation='test';workers=1;ram_mib=256;adjustable=$true}
    if ($manual.guard.active -ne 'manual' -or $manual.guard.stage -ne 'limited' -or
        $manual.decision -ne 'defer' -or $manual.reason -ne 'overload') {throw 'MCP did not see manual relief'}
    if ($CheckRecovery) {
        Send-Mode 5 0x312
        Start-Sleep -Seconds 14
        $after=(Invoke-ShiftTool 'get_status' @{}).guard
        $incident=$after.incidents[0]
        if ($after.active -or $incident.at_ms -ne $manual.guard.incidents[0].at_ms -or
            $incident.outcome -ne 'recovered' -or !$incident.end_ms) {
            throw "Expected one recovered incident after five calm samples. Last sample: $($after.sample | ConvertTo-Json -Compress)"
        }
        "Manual recovery in $($incident.end_ms - $incident.at_ms) ms, last lag $($after.sample.lag_ms) ms"
    }
    [pscustomobject]@{version=$init.result.serverInfo.version;decisions=@($a.decision,$b.decision,$c.decision)
        manual=$manual.guard.active;protected=$manual.reason
        latency_ms=$latency; adapter_idle_cpu_ms_5s=$peerMs
        core_idle_cpu_ms_5s=$coreMs;core_ws_mib=[math]::Round($core.WorkingSet64/1MB,2)
        prior=$prior[0].outcome;sample=$guard.sample
        adapter_ws_mib=[math]::Round($peer.WorkingSet64/1MB,2);journal='off';folder=$dir} | ConvertTo-Json -Depth 5
} finally {
    if($peer -and !$peer.HasExited){$peer.StandardInput.Close();$null=$peer.WaitForExit(3000)}
    if($core -and !$core.HasExited -and $window -ne [IntPtr]::Zero){Send-Mode 104;$null=$core.WaitForExit(5000)}
    foreach($owned in $peer,$core){
        if($owned){if(!$owned.HasExited){$owned.Kill()};$owned.Dispose()}
    }
}
