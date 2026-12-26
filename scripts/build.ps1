#requires -Version 7.0
[CmdletBinding()]
param([switch]$Offline, [switch]$PackageOnly, [switch]$SideBySide, [switch]$Public,
    [string]$OutputRoot, [string]$ExpectedCommit, [switch]$SkipArchive)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$oldFlags=$env:CARGO_ENCODED_RUSTFLAGS
Push-Location -LiteralPath $root
try {
    if ($ExpectedCommit) {
        $actual=git rev-parse --short HEAD
        if($LASTEXITCODE -or $actual -ne $ExpectedCommit){throw "Коммит сменился за время ожидания."}
        $changes=@(git status --porcelain --untracked-files=normal)
        if($LASTEXITCODE -or $changes.Count){throw "Рабочая копия изменилась за время ожидания."}
    }
    . "$PSScriptRoot/lib/PresentMon.ps1"
    $collector=Get-DisplayCollector -Root $root -Offline:$Offline
    $tauri='apps/panel/src-tauri'
    $coreTarget=if ($SideBySide) { 'target/side-by-side' } else { 'target' }
    $version=(Get-Content -Raw -LiteralPath "$tauri/tauri.conf.json" | ConvertFrom-Json).version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid version.' }
    foreach ($manifest in @('crates/shift-core/Cargo.toml', "$tauri/Cargo.toml")) {
        if (!(Get-Content -LiteralPath $manifest).Contains('version = "' + $version + '"')) {
            throw "Version mismatch in $manifest"
        }
    }
    if ($Public -and !$PackageOnly) {
        if ($env:RUSTFLAGS -or $oldFlags) { throw 'Public builds require a clean RUSTFLAGS environment.' }
        # Rust panic locations can otherwise embed the local Cargo cache path.
        $env:CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$env:USERPROFILE=build`u{1f}--remap-path-prefix=$root=shiftapp"
    }
    if (!$PackageOnly) {
        $options = @(if ($Offline) { '--offline' })
        & pnpm --dir apps/panel install --frozen-lockfile @options
        if ($LASTEXITCODE) { throw 'Could not install panel dependencies.' }
        & pnpm --dir apps/panel build
        if ($LASTEXITCODE) { throw 'Could not build the panel assets.' }
        & cargo build --release --locked -p shift-core --target-dir $coreTarget @options
        if ($LASTEXITCODE) { throw 'Could not build the tray.' }
        & cargo build --manifest-path "$tauri/Cargo.toml" --release --locked @options
        if ($LASTEXITCODE) { throw 'Could not build the panel host.' }
    }
    $folder=if($OutputRoot){Join-Path $OutputRoot $version}else{Join-Path $root "target/portable/$version"}
    $null=[IO.Directory]::CreateDirectory("$folder/licenses")
    function Copy-ReleasePart([string]$Source,[string]$Destination) {
        $hash=(Get-FileHash -LiteralPath $Source).Hash
        if (!(Test-Path -LiteralPath $Destination) -or (Get-FileHash -LiteralPath $Destination).Hash -ne $hash) {
            Copy-Item -LiteralPath $Source -Destination $Destination
        }
        if ((Get-FileHash -LiteralPath $Destination).Hash -ne $hash) {throw "Copy failed: $Destination"}
    }
    if (!$SideBySide) {
        Copy-ReleasePart "$tauri/target/release/shift-ui.exe" 'target/release/shift-ui.exe'
    }
    Copy-ReleasePart "$coreTarget/release/shift-core.exe" "$folder/ShiftApp.exe"
    Copy-ReleasePart "$coreTarget/release/shift-mcp.exe" "$folder/shift-mcp.exe"
    Copy-ReleasePart "$coreTarget/release/shift-fps.exe" "$folder/shift-fps.exe"
    Copy-ReleasePart $collector "$coreTarget/release/PresentMon-2.6.1-x64.exe"
    Copy-ReleasePart $collector "$folder/PresentMon-2.6.1-x64.exe"
    Copy-ReleasePart 'licenses/PresentMon.txt' "$folder/licenses/PresentMon.txt"
    Copy-ReleasePart "$tauri/target/release/shift-ui.exe" "$folder/shift-ui.exe"
    foreach ($name in 'OFL.txt','Onest-OFL.txt','FONTLOG.txt') {
        Copy-ReleasePart "crates/shift-core/assets/fonts/$name" "$folder/licenses/$name"
    }
    Copy-ReleasePart 'apps/panel/dist/licenses.txt' "$folder/licenses/panel.txt"
    if ($Public) {
        foreach ($binary in Get-ChildItem -LiteralPath $folder -Filter '*.exe') {
            $data=[IO.File]::ReadAllBytes($binary.FullName)
            foreach ($encoding in @([Text.Encoding]::UTF8, [Text.Encoding]::Unicode)) {
                $text=$encoding.GetString($data)
                foreach ($path in @($env:USERPROFILE,$root)) {
                    if ($text.Contains($path,[StringComparison]::OrdinalIgnoreCase)) {
                        throw "Local build path in $($binary.Name)"
                    }
                }
            }
        }
    }
    if ($SkipArchive) { Write-Output $folder; return }
    $zip=Join-Path (Split-Path -Parent $folder) "ShiftApp-$version-windows-x64.zip"
    Compress-Archive -LiteralPath "$folder/ShiftApp.exe","$folder/shift-ui.exe","$folder/shift-mcp.exe","$folder/shift-fps.exe","$folder/PresentMon-2.6.1-x64.exe","$folder/licenses" -DestinationPath $zip -Force
    Write-Output $zip
} finally { $env:CARGO_ENCODED_RUSTFLAGS=$oldFlags; Pop-Location }
