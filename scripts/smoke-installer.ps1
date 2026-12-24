#requires -Version 7.0
[CmdletBinding()]
param([string]$Previous='0.19.1')
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$version=(Get-Content -Raw -LiteralPath "$root/apps/panel/src-tauri/tauri.conf.json"|ConvertFrom-Json).version
$dir="$root\target\setup-fixture"
$key='HKCU:\Software\ShiftAppSetupFixture'
if ((Test-Path -LiteralPath $dir) -or (Test-Path $key)) {throw 'Fixture already exists. Inspect it first.'}
function Invoke-Fixture([string]$Exe,[string[]]$Options) {
    $p=Start-Process -FilePath $Exe -ArgumentList $Options -WindowStyle Hidden -Wait -PassThru
    if ($p.ExitCode) {throw "Fixture failed: $Exe ($($p.ExitCode))"}
}
function Assert-Fixture([string]$Expected) {
    $info=Get-ItemProperty -LiteralPath $key
    if ($info.DisplayVersion -ne $Expected -or $info.InstallLocation -ne $dir) {throw 'Incorrect install metadata'}
    foreach ($file in Get-ChildItem -File -Recurse -LiteralPath "$root\target\portable\$Expected") {
        $relative=[IO.Path]::GetRelativePath("$root\target\portable\$Expected",$file.FullName)
        if ((Get-FileHash -LiteralPath "$dir\app\$relative").Hash -ne (Get-FileHash -LiteralPath $file.FullName).Hash) {throw $relative}
    }
    $actual=[Reflection.AssemblyName]::GetAssemblyName("$dir\app\CheckUpdate.exe").Version.ToString(3)
    if ($actual -ne $Expected -or (Test-Path "$dir\previous")) {throw 'Incomplete upgrade'}
}
$old=& "$PSScriptRoot/installer.ps1" -Fixture -Previous $Previous
$tests="$root\target\installer\TestUpdate.exe"
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:exe /main:UpdateTests /codepage:65001 /r:System.Web.Extensions.dll /r:System.Windows.Forms.dll "/out:$tests" "$root\installer\CheckUpdate.cs" "$root\installer\UpdateTests.cs"
if ($LASTEXITCODE) {throw 'Update tests did not compile'}
& $tests
if ($LASTEXITCODE) {throw 'Update test failed'}
$new=& "$PSScriptRoot/installer.ps1" -Fixture
Invoke-Fixture $old @('/S')
Assert-Fixture $Previous
Set-Content -LiteralPath "$dir\fixture-user.txt" -Value 'keep'
Invoke-Fixture $new @('/S')
Assert-Fixture $version
Invoke-Fixture $new @('/S')
Assert-Fixture $version
if ((Get-Content -LiteralPath "$dir\fixture-user.txt") -ne 'keep') {throw 'Unexpected data loss'}
Remove-Item -LiteralPath "$dir\fixture-user.txt"
Invoke-Fixture "$dir\Uninstall.exe" @('/S')
if ((Test-Path -LiteralPath $dir) -or (Test-Path $key)) {throw 'Uninstall left files or registry values'}
"OK: isolated install $Previous -> $version -> repair -> uninstall"
