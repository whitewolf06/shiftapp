#requires -Version 7.0
[CmdletBinding()]
param(
    [string]$Nsis="$env:LOCALAPPDATA\tauri\NSIS\makensis.exe",
    [switch]$Fixture,
    [string]$Previous
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$root=Split-Path -Parent $PSScriptRoot
$version=(Get-Content -Raw -LiteralPath "$root/apps/panel/src-tauri/tauri.conf.json" | ConvertFrom-Json).version
if ($Previous) {
    if (!$Fixture) { throw 'Only isolated fixtures may use another version.' }
    $version=$Previous
}
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid release version.' }
if (!(Test-Path -LiteralPath $Nsis)) { $Nsis=(Get-Command makensis.exe).Source }
$compiler="$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$payload="$root\target\portable\$version"
$work="$root\target\installer\$version"
$null=New-Item -ItemType Directory -Force -Path $work
$setup="$work\ShiftApp-$version-Setup-x64.exe"
$options=@()
if ($Fixture) {
    $options+=("/DTEST_ROOT=$root\target\setup-fixture")
    $setup="$work\Fixture-$version.exe"
}
$update="$work\CheckUpdate.exe"
$icon="$root\apps\panel\src-tauri\icons\icon.ico"
"[assembly:System.Reflection.AssemblyVersion(""$version.0"")]" | Set-Content -Encoding ascii -LiteralPath "$work\Version.cs"
& $compiler /nologo /target:winexe /platform:x64 /codepage:65001 /optimize+ /r:System.Web.Extensions.dll /r:System.Windows.Forms.dll "/win32icon:$icon" "/out:$update" "$work\Version.cs" "$root\installer\CheckUpdate.cs"
if ($LASTEXITCODE) {throw 'CheckUpdate build failed'}
& $Nsis /WX /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DPAYLOAD=$payload" "/DUPDATER=$update" "/DOUTPUT=$setup" @options "$root\installer\ShiftApp.nsi" | Out-Host
if ($LASTEXITCODE -or !(Test-Path -LiteralPath $setup)) { throw 'Setup build failed' }
Write-Output $setup
