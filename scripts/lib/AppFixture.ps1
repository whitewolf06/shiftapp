# A private copy of the core blocks on redirected stdin until its owner closes the pipe.
function Start-FixtureApp([string]$Path) {
    $info = [Diagnostics.ProcessStartInfo]::new($Path)
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true
    $info.ArgumentList.Add('--demo-child')
    $child = [Diagnostics.Process]::Start($info)
    try {
        $null = $child.SafeHandle
        $child.PriorityClass = 'Normal'
        return $child
    } catch {
        Close-FixtureApp $child
        throw
    }
}

function Close-FixtureApp($Child) {
    if (!$Child) { return }
    if (!$Child.HasExited) {
        $Child.StandardInput.Close()
        if (!$Child.WaitForExit(3000)) { $Child.Kill(); $Child.WaitForExit() }
    }
    $Child.Dispose()
}
