#requires -Version 7.0
[CmdletBinding()]
param([string]$Exe=(Join-Path $PSScriptRoot '../target/release/shift-core.exe'))
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$exePath=(Resolve-Path -LiteralPath $Exe).ProviderPath
$adapter=Join-Path (Split-Path -Parent $exePath) 'shift-mcp.exe'
$dir=Join-Path $PSScriptRoot ('../target/agents-smoke/'+[Guid]::NewGuid().ToString('N'))
$dir=[IO.Directory]::CreateDirectory($dir).FullName
$settings=Join-Path $dir 'agents-v1.json'
[IO.File]::WriteAllText($settings,'{"enabled":true,"log":"off"}')
if (-not ('ShiftAgentSmoke.Native' -as [type])) {
    Add-Type -Namespace ShiftAgentSmoke -Name Native -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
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
function Send-Mode([int]$Code) {
    $owner=0U
    if ($core.HasExited -or ![ShiftAgentSmoke.Native]::GetWindowThreadProcessId($window,[ref]$owner) -or
        $owner -ne $core.Id -or ![ShiftAgentSmoke.Native]::PostMessageW($window,0x111,$Code,0)) {
        throw 'Refusing to control a different window'
    }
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
    $info=[Diagnostics.ProcessStartInfo]::new($adapter)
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
    $payload=@{operation='build';workers=1;ram_mib=128;job='example';project='demo'}
    $a=Invoke-ShiftTool 'request_resources' $payload
    if($a.mode -ne 'work' -or $a.decision -ne 'allow'){throw "Check headroom: $($a.reason)"}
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
    Start-Sleep -Seconds 5
    $peer.Refresh()
    [pscustomobject]@{version=$init.result.serverInfo.version;decisions=@($a.decision,$b.decision,$c.decision)
        latency_ms=$latency; adapter_idle_cpu_ms_5s=($peer.TotalProcessorTime.TotalMilliseconds-$ms)
        adapter_ws_mib=[math]::Round($peer.WorkingSet64/1MB,2);journal='off';folder=$dir} | ConvertTo-Json
} finally {
    if($peer -and !$peer.HasExited){$peer.StandardInput.Close();$null=$peer.WaitForExit(3000)}
    if($core -and !$core.HasExited -and $window -ne [IntPtr]::Zero){Send-Mode 104;$null=$core.WaitForExit(5000)}
    foreach($owned in $peer,$core){
        if($owned){if(!$owned.HasExited){$owned.Kill()};$owned.Dispose()}
    }
}
