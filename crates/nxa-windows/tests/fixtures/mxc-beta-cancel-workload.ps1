# Fixed cancellation fixture. Both synthetic processes hold separate locks.
$ErrorActionPreference = 'Stop'
$root = [IO.Directory]::GetCurrentDirectory()

function Publish-Marker {
    param([string]$Name, [string]$Text)
    $path = Join-Path $root $Name
    [IO.File]::WriteAllText($path + '.pending', $Text)
    [IO.File]::Move($path + '.pending', $path)
}

if ($env:NXA_MXC_CANCEL_CHILD -eq '1') {
    $lock = [IO.File]::Open((Join-Path $root 'child.lock'), 'CreateNew', 'Write', 'None')
    try {
        Publish-Marker 'child.pid' ([string]$PID)
        Start-Sleep -Seconds 40
        Publish-Marker 'child-late.txt' 'natural exit'
    } finally {
        $lock.Dispose()
    }
    exit 0
}

$reader = [Console]::OpenStandardInput()
if ($reader.ReadByte() -ne 110 -or $reader.ReadByte() -ne -1) { exit 12 }
$parentLock = [IO.File]::Open((Join-Path $root 'parent.lock'), 'CreateNew', 'Write', 'None')
$child = $null
try {
    Publish-Marker 'parent.pid' ([string]$PID)
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $env:NXA_MXC_POWERSHELL
    $start.Arguments = '-NoLogo -NoProfile -NonInteractive -EncodedCommand ' + $env:NXA_MXC_WORKLOAD
    $start.WorkingDirectory = $root
    $start.UseShellExecute = $false
    $start.EnvironmentVariables['NXA_MXC_CANCEL_CHILD'] = '1'
    $child = [Diagnostics.Process]::Start($start)
    $limit = [Diagnostics.Stopwatch]::StartNew()
    $marker = Join-Path $root 'child.pid'
    while (-not [IO.File]::Exists($marker) -and $limit.ElapsedMilliseconds -lt 7000 -and
            -not $child.HasExited) {
        Start-Sleep -Milliseconds 25
    }
    if (-not [IO.File]::Exists($marker) -or $child.HasExited -or
            [IO.File]::ReadAllText($marker) -ne [string]$child.Id) { exit 13 }

    $out = [Console]::OpenStandardOutput()
    $err = [Console]::OpenStandardError()
    $bytes = [Text.Encoding]::ASCII.GetBytes("nxa-stdin=110,-1`nnxa-cancel-ready`n")
    $out.Write($bytes, 0, $bytes.Length)
    $out.Flush()
    $bytes = [Text.Encoding]::ASCII.GetBytes("nxa-cancel-stderr`n")
    $err.Write($bytes, 0, $bytes.Length)
    $err.Flush()
    Publish-Marker 'cancel-ready.txt' 'ready'
    Start-Sleep -Seconds 45
    Publish-Marker 'parent-late.txt' 'natural exit'
} finally {
    if ($null -ne $child) { $child.Dispose() }
    $parentLock.Dispose()
}
