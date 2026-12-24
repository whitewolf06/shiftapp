#requires -Version 7.0
# Paint only our hidden test windows, never capture the user's desktop.
[CmdletBinding()]
param()
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    cargo test --locked --offline --release -p shift-core --bin shift-core -j 1 guard::dialog::tests::bench::compare_native_dialogs -- --ignored --exact --test-threads=1 --nocapture
    if ($LASTEXITCODE) { throw 'Dialog probe failed' }
} finally { Pop-Location }

Add-Type -AssemblyName System.Drawing
foreach ($name in 'manual','ask','limited','system') {
    $path = Join-Path $root "target/dialog/$name"
    $bytes = [IO.File]::ReadAllBytes("$path.bgra")
    $w = [BitConverter]::ToInt32($bytes,0)
    $h = [BitConverter]::ToInt32($bytes,4)
    if ($w -lt 1 -or $w -gt 4096 -or $h -lt 1 -or $h -gt 4096 -or $bytes.Length -ne 8+4*$w*$h) { throw "Invalid bitmap $name" }
    $format = [Drawing.Imaging.PixelFormat]::Format32bppRgb
    $bitmap = [Drawing.Bitmap]::new($w,$h,$format)
    try {
        $dest = $bitmap.LockBits([Drawing.Rectangle]::new(0,0,$w,$h),'WriteOnly',$format)
        try { [Runtime.InteropServices.Marshal]::Copy($bytes,8,$dest.Scan0,$bytes.Length-8) }
        finally { $bitmap.UnlockBits($dest) }
        $bitmap.Save("$path.png", [Drawing.Imaging.ImageFormat]::Png)
    } finally { $bitmap.Dispose() }
}
