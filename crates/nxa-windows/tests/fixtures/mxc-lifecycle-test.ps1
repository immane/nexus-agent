# Fixed launch-rejection, stdio, and timeout workloads.
function Invoke-MxcFailedAdmission {
    param($TestHost, [string]$Root, [bool]$Run)

    $marker = Join-Path $Root 'launch-marker.txt'
    $workload = '[IO.File]::WriteAllText((Join-Path $env:NXA_MXC_CHECKOUT ''launch-marker.txt''), ''started'')'
    $policy = New-MxcTestPolicy $TestHost $Root $workload
    $valid = Join-Path $Root 'valid.json'
    Write-MxcTestPolicy $valid $policy
    Assert-MxcTestRequest $TestHost $valid

    # The pinned backend accepts this request's shape but cannot enforce LPAC.
    $policy.processContainer = @{ leastPrivilege = $true }
    $invalid = Join-Path $Root 'invalid.json'
    Write-MxcTestPolicy $invalid $policy
    Assert-MxcTestRequest $TestHost $invalid -RejectLpac
    if ($Run) {
        $rejected = Invoke-MxcTestExecutor $TestHost $invalid
        Show-MxcTestOutput $rejected
        if ($rejected.ExitCode -eq 0 -or ($rejected.Stderr + $rejected.Stdout) -notmatch '\bLPAC\b' -or
            [IO.File]::Exists($marker)) {
            throw 'The unsupported policy was not confirmed rejected without running the command.'
        }
        $control = Invoke-MxcTestExecutor $TestHost $valid
        Show-MxcTestOutput $control
        if ($control.ExitCode -ne 0 -or [IO.File]::ReadAllText($marker) -cne 'started') {
            throw 'The valid launch marker control failed.'
        }
    }
}

function Invoke-MxcProcessIo {
    param($TestHost, [string]$Root, [bool]$Run)

    $failures = @()
    foreach ($phase in @('Launch', 'Stdin', 'Output', 'Combined')) {
        Write-Host "MXC ProcessIo / $phase"
        try {
            Invoke-MxcProcessIoPhase $TestHost $Root $phase $Run
        } catch {
            $failures += $phase
            Write-Host "MXC ProcessIo / ${phase}: $($_.Exception.Message)"
        }
    }
    if ($failures.Count -ne 0) {
        throw "MXC ProcessIo failed in: $($failures -join ', '). See phase diagnostics."
    }
}

function Invoke-MxcProcessIoPhase {
    param($TestHost, [string]$Root, [string]$Phase, [bool]$Run)

    $workload = @'
$ErrorActionPreference = 'Stop'
$phase = $env:NXA_MXC_IO_PHASE
$progress = Join-Path $env:NXA_MXC_CHECKOUT 'io-progress.txt'
[IO.File]::WriteAllText($progress, "started`n")
if ($phase -in @('Stdin', 'Combined')) {
    $stream = [Console]::OpenStandardInput()
    $first = $stream.ReadByte()
    [IO.File]::AppendAllText($progress, "stdin-first=$first`n")
    $second = $stream.ReadByte()
    [IO.File]::AppendAllText($progress, "stdin-second=$second`n")
    if ($first -ne 110 -or $second -ne -1) {
        throw 'Expected one fixture byte and EOF on stdin.'
    }
}
if ($phase -in @('Output', 'Combined')) {
    [Console]::Out.Write('nxa-out:' + ('o' * 65536))
    [Console]::Error.Write('nxa-err:' + ('e' * 65536))
}
[IO.File]::AppendAllText($progress, "completed`n")
'@

    $project = Join-Path $Root $Phase
    [void][IO.Directory]::CreateDirectory($project)
    $policy = New-MxcTestPolicy $TestHost $project $workload @("NXA_MXC_IO_PHASE=$Phase")
    $config = Join-Path $Root "$Phase.json"
    Write-MxcTestPolicy $config $policy
    Assert-MxcTestRequest $TestHost $config
    if (-not $Run) { return }

    $checkStdin = $Phase -in @('Stdin', 'Combined')
    $checkOutput = $Phase -in @('Output', 'Combined')
    $stdin = if ($checkStdin) { 'n' } else { '' }
    $progress = Join-Path $project 'io-progress.txt'
    $reply = $null
    try {
        $reply = Invoke-MxcTestExecutor $TestHost $config -StdinText $stdin
        if ($reply.ExitCode -ne 0) {
            throw 'The workload exited unsuccessfully.'
        }
        $expectedProgress = if ($checkStdin) {
            "started`nstdin-first=110`nstdin-second=-1`ncompleted`n"
        } else {
            "started`ncompleted`n"
        }
        if (-not [IO.File]::Exists($progress) -or [IO.File]::ReadAllText($progress) -cne $expectedProgress) {
            throw 'The workload did not produce the expected progress markers.'
        }
        if ($checkOutput) {
            $outMarker = 'nxa-out:' + ('o' * 65536)
            $errMarker = 'nxa-err:' + ('e' * 65536)
            if (-not $reply.Stdout.Contains($outMarker) -or
                -not $reply.Stderr.Contains($errMarker) -or $reply.Stdout.Contains($errMarker) -or
                $reply.Stderr.Contains($outMarker)) {
                throw 'The output markers were missing or mixed.'
            }
        }
        Write-Host "MXC ProcessIo / ${Phase}: passed."
    } catch {
        try {
            if ([IO.File]::Exists($progress)) {
                $state = [IO.File]::ReadAllText($progress).Trim() -replace '\r?\n', '; '
                Write-Host "Workload progress: $state"
            } else {
                Write-Host 'Workload progress: no marker (startup or fixture write not confirmed).'
            }
        } catch {
            Write-Host 'Workload progress: marker could not be read.'
        }
        if ($null -ne $reply) {
            Write-Host "Executor exit $($reply.ExitCode); stdout $($reply.Stdout.Length), stderr $($reply.Stderr.Length) characters."
            Show-MxcProcessIoStderr $TestHost $Root $reply.Stderr
        }
        throw
    }
}

function Show-MxcProcessIoStderr {
    param($TestHost, [string]$Root, [string]$Stderr)

    if (-not $Stderr) { return }
    $text = $Stderr -replace 'nxa-(?:out|err):[oe]{128,}', '[fixture payload omitted]'
    $paths = @($Root, $TestHost.Executor, $TestHost.Temp, $TestHost.LocalAppData, $env:USERPROFILE)
    foreach ($path in ($paths | Where-Object { $_ } | Sort-Object Length -Descending)) {
        $text = $text -replace ([regex]::Escape($path)), '[local path]'
        $escapedPath = $path.Replace('\', '\\')
        $text = $text -replace ([regex]::Escape($escapedPath)), '[local path]'
    }
    if ($text.Length -gt 2048) {
        $text = $text.Substring(0, 1024) + "`n[stderr excerpt truncated]`n" +
            $text.Substring($text.Length - 1024)
    }
    Write-Host "Executor stderr:`n$($text.Trim())"
}

function Assert-MxcProcessExited {
    param([int]$ProcessId)

    try {
        $process = [Diagnostics.Process]::GetProcessById($ProcessId)
    } catch [ArgumentException] {
        return
    }
    try {
        if (-not $process.WaitForExit(2000)) {
            throw "Fixture process $ProcessId is still live after the timeout."
        }
    } finally {
        $process.Dispose()
    }
}

function Invoke-MxcTimedOutTree {
    param($TestHost, [string]$Root, [bool]$Run)

    $workload = @'
$ErrorActionPreference = 'Stop'
$root = $env:NXA_MXC_CHECKOUT
if ($env:NXA_MXC_PHASE -eq 'child') {
    $lock = [IO.File]::Open((Join-Path $root 'locked.txt'), 'CreateNew', 'Write', 'None')
    try {
        [IO.File]::WriteAllText((Join-Path $root 'child.pid'), [string]$PID)
        Start-Sleep -Seconds 90
    } finally {
        $lock.Dispose()
    }
    exit 91
}
$start = [Diagnostics.ProcessStartInfo]::new()
$start.FileName = $env:NXA_MXC_POWERSHELL
$start.Arguments = '-NoLogo -NoProfile -NonInteractive -EncodedCommand ' + $env:NXA_MXC_WORKLOAD
$start.WorkingDirectory = $root
$start.UseShellExecute = $false
$start.EnvironmentVariables['NXA_MXC_PHASE'] = 'child'
$child = [Diagnostics.Process]::Start($start)
try {
    [IO.File]::WriteAllText((Join-Path $root 'parent.pid'), [string]$PID)
    $child.WaitForExit()
    exit $child.ExitCode
} finally {
    $child.Dispose()
}
'@
    $policy = New-MxcTestPolicy $TestHost $Root $workload
    $policy.process.timeout = 12000
    $config = Join-Path $Root 'policy.json'
    Write-MxcTestPolicy $config $policy
    Assert-MxcTestRequest $TestHost $config
    if ($Run) {
        $reply = Invoke-MxcTestExecutor $TestHost $config
        Show-MxcTestOutput $reply
        if ($reply.ExitCode -eq 0 -or ($reply.Stderr + $reply.Stdout) -notmatch '\btimed out\b') {
            throw 'MXC did not report the requested workload timeout.'
        }
        foreach ($name in @('parent.pid', 'child.pid')) {
            $processId = [int][IO.File]::ReadAllText((Join-Path $Root $name))
            if ($processId -le 0) { throw 'Invalid fixture PID marker.' }
            Assert-MxcProcessExited $processId
        }
        $lock = [IO.File]::Open((Join-Path $Root 'locked.txt'), 'Open', 'Write', 'None')
        $lock.Dispose()
        Write-Host 'Timeout verified with parent and child gone, lock released, and output EOF.'
    }
}
