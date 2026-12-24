# Pinned official console binary. Never install a service or download at runtime.
function Get-DisplayCollector([string]$Root, [switch]$Offline) {
    $name='PresentMon-2.6.1-x64.exe'
    $file=Join-Path $Root "target/$name"
    if (!(Test-Path -LiteralPath $file)) {
        if ($Offline) { throw "Missing $file. Run scripts/build.ps1 once online." }
        $null=[IO.Directory]::CreateDirectory((Split-Path -Parent $file))
        $temp="$file.$PID.download"
        try {
            Invoke-WebRequest "https://github.com/GameTechDev/PresentMon/releases/download/v2.6.1/$name" -OutFile $temp -TimeoutSec 60
            Assert-DisplayCollector $temp
            Move-Item -LiteralPath $temp -Destination $file
        } finally {
            if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp }
        }
    }
    Assert-DisplayCollector $file
    return $file
}

function Assert-DisplayCollector([string]$File) {
    if ((Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash -ne '809c339627136cb618b1c702a330045614d90bed42a9a4c74f0d817d8142845a') {
        throw "PresentMon 2.6.1 checksum mismatch: $File"
    }
}
