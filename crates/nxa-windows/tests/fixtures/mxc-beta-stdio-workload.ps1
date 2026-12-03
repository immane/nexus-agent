# Fixed synthetic workload shared by the explicit host control and MXC.
$ErrorActionPreference = 'Stop'
$root = [IO.Directory]::GetCurrentDirectory()
if ($env:NXA_MXC_BETA_CHILD -eq '1') {
    $lock = [IO.File]::Open((Join-Path $root 'child.lock'), 'CreateNew', 'Write', 'None')
    try {
        $pending = Join-Path $root 'starting.pid'
        [IO.File]::WriteAllText($pending, [string]$PID)
        [IO.File]::Move($pending, (Join-Path $root 'child.pid'))
        Start-Sleep -Seconds 30
        [IO.File]::WriteAllText((Join-Path $root 'child-late.txt'), 'natural exit')
    } finally {
        $lock.Dispose()
    }
    exit 0
}

$reader = [Console]::OpenStandardInput()
$first = $reader.ReadByte()
$second = $reader.ReadByte()
$out = [Console]::OpenStandardOutput()
$err = [Console]::OpenStandardError()
$ascii = [Text.Encoding]::ASCII
$observation = $ascii.GetBytes("nxa-stdin=$first,$second`n")
$out.Write($observation, 0, $observation.Length)
$out.Flush()
if ($first -ne 110 -or $second -ne -1) { exit 12 }

if ($env:NXA_MXC_BETA_TREE -eq '1') {
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $env:NXA_MXC_POWERSHELL
    $start.Arguments = '-NoLogo -NoProfile -NonInteractive -EncodedCommand ' + $env:NXA_MXC_WORKLOAD
    $start.WorkingDirectory = $root
    $start.UseShellExecute = $false
    $start.EnvironmentVariables['NXA_MXC_BETA_CHILD'] = '1'
    $child = [Diagnostics.Process]::Start($start)
    try {
        $deadline = [Diagnostics.Stopwatch]::StartNew()
        $pidFile = Join-Path $root 'child.pid'
        while ((-not [IO.File]::Exists($pidFile) -or [IO.File]::ReadAllText($pidFile) -ne [string]$child.Id) -and
                $deadline.ElapsedMilliseconds -lt 5000 -and -not $child.HasExited) {
            Start-Sleep -Milliseconds 25
        }
        if (-not [IO.File]::Exists($pidFile) -or [IO.File]::ReadAllText($pidFile) -ne [string]$child.Id -or
            $child.HasExited) { exit 13 }
        # Positive control: the child is live and holding the exclusive lock.
        $opened = $null
        try {
            $opened = [IO.File]::Open((Join-Path $root 'child.lock'), 'Open', 'Write', 'None')
        } catch [IO.IOException] {
            if (($_.Exception.HResult -band 0xffff) -ne 32) { throw }
        }
        if ($null -ne $opened) { $opened.Dispose(); exit 14 }
        [IO.File]::WriteAllText((Join-Path $root 'parent-saw-live-child.txt'), 'ready')
    } finally {
        $child.Dispose()
    }
}

$bytes = $ascii.GetBytes('nxa-out:' + ('o' * 65536))
$out.Write($bytes, 0, $bytes.Length)
$out.Flush()
$bytes = $ascii.GetBytes('nxa-err:' + ('e' * 65536))
$err.Write($bytes, 0, $bytes.Length)
$err.Flush()
