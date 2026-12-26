#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string]$Runner,
    [ValidateRange(2048,32768)] [int]$RamMiB=4096
)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$runnerPath=(Resolve-Path -LiteralPath $Runner).Path
if([IO.Path]::GetFileName($runnerPath) -ne 'shift-mcp.exe'){throw 'Укажи shift-mcp.exe из запущенной сборки.'}
$head=git -C $root rev-parse --short HEAD
if($LASTEXITCODE -or $head -notmatch '^[0-9a-f]{7,12}$'){throw 'Не удалось определить коммит.'}
$changes=@(git -C $root status --porcelain --untracked-files=normal)
if($LASTEXITCODE -or $changes.Count){throw "Зафиксируй изменения перед постановкой сборки в очередь."}
$job="$head-$([Guid]::NewGuid().ToString('N').Substring(0,8))"
$runRoot=Join-Path $root "target/queued-runs/$job"

# The runner owns the reservation. It returns success only after the build finishes.
& $runnerPath --queue-build shiftapp $job 1 $RamMiB -- (Get-Command pwsh.exe).Source -NoProfile -NonInteractive -File (Join-Path $PSScriptRoot 'build.ps1') -Offline -SideBySide -OutputRoot $runRoot -ExpectedCommit $head -SkipArchive
if($LASTEXITCODE -ne 0){exit $LASTEXITCODE}

$version=(Get-Content -Raw -LiteralPath (Join-Path $root 'apps/panel/src-tauri/tauri.conf.json')|ConvertFrom-Json).version
$folder=Join-Path $runRoot $version
$exe=(Resolve-Path -LiteralPath (Join-Path $folder 'ShiftApp.exe')).Path
$null=Get-Item -LiteralPath (Join-Path $folder 'shift-ui.exe'),(Join-Path $folder 'shift-mcp.exe')

if(-not ('ShiftQueueRestart.Native' -as [type])){
    Add-Type -Namespace ShiftQueueRestart -Name Native -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll", EntryPoint="FindWindowW", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
public static extern IntPtr FindWindow(string cls, string title);
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
[System.Runtime.InteropServices.DllImport("user32.dll", EntryPoint="PostMessageW")]
public static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr w, IntPtr l);
'@
}

function Get-ShiftAppCoreWindow {
    $hwnd=[ShiftQueueRestart.Native]::FindWindow('ShiftApp.Core','ShiftApp')
    if($hwnd -eq [IntPtr]::Zero){return}
    [uint32]$owner=0
    if([ShiftQueueRestart.Native]::GetWindowThreadProcessId($hwnd,[ref]$owner)){
        [pscustomobject]@{Handle=$hwnd;ProcessId=$owner}
    }
}

$oldPath=$null
$oldWindow=Get-ShiftAppCoreWindow
if($oldWindow){
    $old=Get-Process -Id $oldWindow.ProcessId
    $oldPath=$old.Path
    # The runner must be next to the process the user agreed to replace.
    if((Split-Path -Parent $oldPath) -ne (Split-Path -Parent $runnerPath) -or
        [IO.Path]::GetFileName($oldPath) -notin @('ShiftApp.exe','shift-core.exe')){
        throw 'За время ожидания активная копия ShiftApp сменилась. Перезапуск отменён.'
    }
    [uint32]$owner=0
    if(![ShiftQueueRestart.Native]::GetWindowThreadProcessId($oldWindow.Handle,[ref]$owner) -or
        $owner -ne $old.Id -or ![ShiftQueueRestart.Native]::PostMessage($oldWindow.Handle,0x10,[IntPtr]::Zero,[IntPtr]::Zero)){
        throw 'Не удалось штатно закрыть ShiftApp.'
    }
    if(!$old.WaitForExit(15000)){throw 'ShiftApp ещё завершает работу. Принудительное закрытие пропущено.'}
}

$next=Start-Process -FilePath $exe -WorkingDirectory $folder -WindowStyle Hidden -PassThru
$watch=[Diagnostics.Stopwatch]::StartNew()
while($watch.Elapsed.TotalSeconds -lt 10 -and !$next.HasExited){
    $window=Get-ShiftAppCoreWindow
    if($window -and $window.ProcessId -eq $next.Id){
        "ShiftApp $head запущен (PID $($next.Id))."
        exit 0
    }
    Start-Sleep -Milliseconds 150
}
if($next.HasExited -and $oldPath -and !(Get-ShiftAppCoreWindow)){
    Start-Process -FilePath $oldPath -WorkingDirectory (Split-Path -Parent $oldPath) -WindowStyle Hidden
}
throw 'Окно новой копии ShiftApp не появилось.'
