# Beta I/O diagnosis only. Never run an actual project or a model command.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$MxcExecutor,
    [switch]$Run
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'mxc-test-host.ps1')
. (Join-Path $PSScriptRoot 'mxc-lifecycle-test.ps1')
$testHost = Get-MxcTestHost $MxcExecutor
$workload = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'mxc-beta-stdio-workload.ps1'))
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($workload))
$root = New-MxcTestRoot $testHost
$results = @()
$cleanupFailed = $false
try {
    $version = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
    Write-Host "Windows $($version.DisplayVersion) build $($version.CurrentBuildNumber).$($version.UBR); MXC v1.1.0 x64"
    if ($Run) {
        Write-Host 'Only the verified MXC release executor may emit its required host lifecycle diagnostics.'
        $rustc = Get-Command rustc.exe -CommandType Application | Select-Object -First 1
        $source = Join-Path $PSScriptRoot 'mxc-raw-stdio.rs'
        $runner = Join-Path $root 'raw-stdio.exe'
        & $rustc.Source --target x86_64-pc-windows-msvc --edition 2024 $source -o $runner
        if ($LASTEXITCODE -ne 0) { throw 'The test-only raw stdio runner failed to compile.' }
    }
    $results = foreach ($case in @('HostRaw', 'MxcRaw', 'MxcForegroundExit')) {
        Write-Host "`n=== $case ==="
        $project = Join-Path $root $case
        [void][IO.Directory]::CreateDirectory($project)
        try {
            if ($case -eq 'HostRaw') {
                # This fixed, synthetic host control is never a fallback.
                if (-not $Run) {
                    [pscustomobject]@{ Case = $case; Status = 'NOT RUN'; Detail = 'Host control requires -Run.' }
                    continue
                }
                & $runner host $testHost.PowerShell $project $encoded | Out-Host
            } else {
                $tree = if ($case -eq 'MxcForegroundExit') { '1' } else { '0' }
                $policy = New-MxcTestPolicy $testHost $project $workload @("NXA_MXC_BETA_TREE=$tree")
                $policy.process.env += "SystemDrive=$([IO.Path]::GetPathRoot($testHost.Windows).TrimEnd('\'))"
                $policy.process.timeout = 12000
                $config = Join-Path $project 'policy.json'
                Write-MxcTestPolicy $config $policy
                Assert-MxcTestRequest $testHost $config
                if (-not $Run) {
                    [pscustomobject]@{ Case = $case; Status = 'PROBE ONLY'; Detail = '' }
                    continue
                }
                $mode = if ($case -eq 'MxcForegroundExit') { 'mxc-foreground' } else { 'mxc' }
                & $runner $mode $testHost.Executor $project $config | Out-Host
            }
            $transportPassed = $LASTEXITCODE -eq 0
            $transportStatus = if ($transportPassed) { 'PASS' } else { 'FAIL' }
            Write-Host "raw byte transport: $transportStatus"
            if ($case -eq 'MxcForegroundExit') {
                if (-not [IO.File]::Exists((Join-Path $project 'parent-saw-live-child.txt'))) {
                    throw 'The foreground process did not confirm a live child holding the lock.'
                }
                $childId = [int][IO.File]::ReadAllText((Join-Path $project 'child.pid'))
                if ($childId -le 0) { throw 'The fixture child ID was invalid.' }
                Assert-MxcProcessExited $childId
                $lock = [IO.File]::Open((Join-Path $project 'child.lock'), 'Open', 'Write', 'None')
                $lock.Dispose()
                if ([IO.File]::Exists((Join-Path $project 'child-late.txt'))) {
                    throw 'The child reached natural completion rather than being cleaned up on foreground exit.'
                }
                Write-Host 'foreground cleanup: PASS; live child exited, lock released, no late marker'
            }
            if (-not $transportPassed) { throw 'Raw byte transport or fixture failed.' }
            [pscustomobject]@{ Case = $case; Status = 'PASS'; Detail = '' }
        } catch {
            [pscustomobject]@{ Case = $case; Status = 'FAIL'; Detail = $_.Exception.Message }
        }
    }
} finally {
    try {
        [IO.Directory]::Delete($root, $true)
    } catch {
        $cleanupFailed = $true
        Write-Warning 'Beta raw-stdio fixture cleanup failed; inspect the disposable nxa-mxc-probe directory.'
    }
}
$results | Format-Table -AutoSize -Wrap
if ($cleanupFailed -or $results.Status -contains 'FAIL') { exit 1 }
exit 0
