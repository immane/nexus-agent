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

    $workload = @'
$ErrorActionPreference = 'Stop'
$stream = [Console]::OpenStandardInput()
if ($stream.ReadByte() -ne 110 -or $stream.ReadByte() -ne -1) {
    throw 'Expected one fixture byte and EOF on stdin.'
}
[Console]::Out.Write('nxa-out:' + ('o' * 65536))
[Console]::Error.Write('nxa-err:' + ('e' * 65536))
'@
    $policy = New-MxcTestPolicy $TestHost $Root $workload
    $config = Join-Path $Root 'policy.json'
    Write-MxcTestPolicy $config $policy
    Assert-MxcTestRequest $TestHost $config
    if ($Run) {
        $reply = Invoke-MxcTestExecutor $TestHost $config -StdinText 'n'
        $outMarker = 'nxa-out:' + ('o' * 65536)
        $errMarker = 'nxa-err:' + ('e' * 65536)
        if ($reply.ExitCode -ne 0 -or -not $reply.Stdout.Contains($outMarker) -or
            -not $reply.Stderr.Contains($errMarker) -or $reply.Stdout.Contains($errMarker) -or
            $reply.Stderr.Contains($outMarker)) {
            throw "Stdio markers were missing or mixed (exit $($reply.ExitCode); stdout $($reply.Stdout.Length), stderr $($reply.Stderr.Length) characters)."
        }
        Write-Host 'Stdin EOF, separate output markers, and both output EOFs verified.'
    }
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
