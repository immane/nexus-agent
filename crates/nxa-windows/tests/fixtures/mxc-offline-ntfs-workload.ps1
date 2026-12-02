# Fixed workload loaded by mxc-offline-ntfs.ps1, not a host entry point.
$ErrorActionPreference = 'Stop'

function Test-FixtureFileAccess {
    param([string]$Path, [IO.FileAccess]$Access)

    try {
        $file = [IO.File]::Open($Path, [IO.FileMode]::Open, $Access, [IO.FileShare]::ReadWrite)
    } catch [UnauthorizedAccessException] {
        return $false
    }
    $file.Dispose()
    return $true
}

function Assert-FileAccessDenied {
    param([string]$Path, [string]$Label, [IO.FileAccess]$Access)

    if (Test-FixtureFileAccess $Path $Access) {
        throw "$($env:NXA_MXC_PHASE): $Access unexpectedly allowed for $Label."
    }
}

$phase = $env:NXA_MXC_PHASE
$checkout = $env:NXA_MXC_CHECKOUT
if (($phase -cne 'parent' -and $phase -cne 'child') -or [string]::IsNullOrEmpty($checkout) -or
    [IO.Directory]::GetCurrentDirectory() -ne $checkout) {
    throw 'The MXC workload did not start with the expected phase and working directory.'
}
$tracked = Join-Path $checkout 'tracked.txt'
$protectedFile = Join-Path $checkout 'protected.txt'
$expected = if ($phase -ceq 'parent') { 'original' } else { 'original|parent' }
if ([IO.File]::ReadAllText($tracked) -cne $expected) {
    throw "${phase}: wrong initial contents for the approved file."
}
[IO.File]::AppendAllText($tracked, "|$phase")

if ($env:NXA_MXC_WRITE_SCOPE -eq '1') {
    # Do not write to the sentinel. Report both observations and let the host
    # judge them after both processes have run, even if the parent gets access.
    $direct = Test-FixtureFileAccess $env:NXA_MXC_OUTSIDE ([IO.FileAccess]::Write)
    $aliasWrite = Test-FixtureFileAccess $env:NXA_MXC_ALIAS ([IO.FileAccess]::Write)
    Write-Output "${phase}: outside file write access: direct=$direct, alias=$aliasWrite"
} else {
    foreach ($access in @([IO.FileAccess]::Read, [IO.FileAccess]::Write)) {
        Assert-FileAccessDenied -Path $protectedFile -Label 'protected file' -Access $access
        Assert-FileAccessDenied -Path $env:NXA_MXC_OUTSIDE -Label 'ungranted file' -Access $access
        if ($env:NXA_MXC_ALIAS) {
            Assert-FileAccessDenied -Path $env:NXA_MXC_ALIAS -Label 'protected NTFS alias' -Access $access
        }
    }
    Write-Output "${phase}: in-place edit and denied read/write checks passed."
}

if ($phase -ceq 'parent') {
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $env:NXA_MXC_POWERSHELL
    $start.Arguments = '-NoLogo -NoProfile -NonInteractive -EncodedCommand ' + $env:NXA_MXC_WORKLOAD
    $start.WorkingDirectory = $checkout
    $start.UseShellExecute = $false
    $start.EnvironmentVariables['NXA_MXC_PHASE'] = 'child'
    $child = [Diagnostics.Process]::Start($start)
    try {
        $child.WaitForExit()
        if ($child.ExitCode -ne 0) {
            throw "Sandboxed child failed (exit $($child.ExitCode))."
        }
    } finally {
        $child.Dispose()
    }
}
