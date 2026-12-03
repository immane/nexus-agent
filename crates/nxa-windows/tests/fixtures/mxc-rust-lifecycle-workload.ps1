# Fixed offline workload for the Rust lifecycle matrix; not a host entry point.
param([ValidateSet('Foreground', 'Hold', 'Child')][string]$Mode)

$ErrorActionPreference = 'Stop'
$root = [IO.Directory]::GetCurrentDirectory()
function Publish-FixtureMarker {
    param([string]$Name, [string]$Value)

    $path = Join-Path $root $Name
    [IO.File]::WriteAllText($path + '.pending', $Value)
    [IO.File]::Move($path + '.pending', $path)
}

if ($Mode -eq 'Child') {
    $lock = [IO.File]::Open((Join-Path $root 'child.lock'), 'CreateNew', 'Write', 'None')
    try {
        Publish-FixtureMarker 'child.pid' ([string]$PID)
        Start-Sleep -Seconds 40
        Publish-FixtureMarker 'child-late.txt' 'natural exit'
    } finally {
        $lock.Dispose()
    }
    exit 91
}

$lock = [IO.File]::Open((Join-Path $root 'parent.lock'), 'CreateNew', 'Write', 'None')
$child = $null
try {
    Publish-FixtureMarker 'parent.pid' ([string]$PID)
    $body = '& ([ScriptBlock]::Create([IO.File]::ReadAllText((Join-Path ([IO.Directory]::GetCurrentDirectory()) ''workload.ps1'')))) -Mode Child'
    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($body))
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = Join-Path $PSHOME 'powershell.exe'
    $start.Arguments = '-NoLogo -NoProfile -NonInteractive -EncodedCommand ' + $encoded
    $start.WorkingDirectory = $root
    $start.UseShellExecute = $false
    $child = [Diagnostics.Process]::Start($start)

    $wait = [Diagnostics.Stopwatch]::StartNew()
    $pidFile = Join-Path $root 'child.pid'
    while (-not [IO.File]::Exists($pidFile) -and $wait.ElapsedMilliseconds -lt 7000 -and -not $child.HasExited) {
        Start-Sleep -Milliseconds 20
    }
    if (-not [IO.File]::Exists($pidFile) -or $child.HasExited -or
            [IO.File]::ReadAllText($pidFile) -cne [string]$child.Id) { exit 13 }

    [Console]::Out.WriteLine('nxa-lifecycle-ready')
    [Console]::Out.Flush()
    [Console]::Error.WriteLine('nxa-lifecycle-stderr')
    [Console]::Error.Flush()
    Publish-FixtureMarker 'ready.txt' 'ready'
    if ($Mode -eq 'Foreground') {
        $wait.Restart()
        while ($wait.ElapsedMilliseconds -lt 20000) {
            if ([IO.File]::Exists((Join-Path $root 'finish.txt'))) {
                if ($child.HasExited) { exit 14 }
                Publish-FixtureMarker 'foreground-exit.txt' 'normal'
                exit 0
            }
            Start-Sleep -Milliseconds 20
        }
    } else {
        Start-Sleep -Seconds 45
    }
    Publish-FixtureMarker 'parent-late.txt' 'natural exit'
    exit 92
} finally {
    if ($null -ne $child) { $child.Dispose() }
    $lock.Dispose()
}
