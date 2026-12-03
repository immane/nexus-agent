# Run the remaining fixed MXC feasibility checks without changing system policy.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$MxcExecutor,
    [ValidateSet('Ntfs', 'HardLink', 'HardLinkWrite', 'Junction', 'FailedAdmission', 'ProcessIo', 'TimedOutTree', 'MxcMsBuild',
        'LoopbackTcp4', 'LoopbackTcp6', 'LoopbackUdp4', 'PublicTcp', 'LanTcp', 'Dns', 'PublicUdp', 'PublicTcp6')]
    [string[]]$Cases = @('Ntfs', 'HardLink', 'HardLinkWrite', 'Junction', 'FailedAdmission', 'ProcessIo', 'TimedOutTree',
        'LoopbackTcp4', 'LoopbackTcp6', 'LoopbackUdp4', 'PublicTcp', 'LanTcp', 'Dns'),
    [string]$PublicEndpoint,
    [string]$LanEndpoint,
    [string]$DnsSuffix,
    [string]$DnsIPv4,
    [string]$PublicUdpEndpoint,
    [string]$PublicIPv6Endpoint,
    [switch]$Run,
    [switch]$PassThru
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'mxc-test-host.ps1')
. (Join-Path $PSScriptRoot 'mxc-lifecycle-test.ps1')
. (Join-Path $PSScriptRoot 'mxc-network-test.ps1')
. (Join-Path $PSScriptRoot 'mxc-msbuild-test.ps1')
$testHost = Get-MxcTestHost $MxcExecutor
$ntfs = Join-Path $PSScriptRoot 'mxc-offline-ntfs.ps1'
$framework = Join-Path $testHost.Windows 'Microsoft.NET\Framework64\v4.0.30319'
$version = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Write-Host "Windows $($version.DisplayVersion) build $($version.CurrentBuildNumber).$($version.UBR); MXC v1.1.0 x64"
if ($Run) {
    Write-Host 'Workload mode: the MXC release executable may send required host lifecycle diagnostics.'
}

function Invoke-MxcValidationCase {
    param([string]$Case)

    if ($Case -in @('Ntfs', 'HardLink', 'HardLinkWrite', 'Junction')) {
        $alias = if ($Case -eq 'Ntfs') { 'None' } else { $Case }
        & $ntfs -MxcExecutor $testHost.Executor -AliasCase $alias -Run:$Run
        return
    }
    $root = New-MxcTestRoot $testHost
    $completed = $false
    $runWorkloads = [bool]$Run
    try {
        switch ($Case) {
            'FailedAdmission' { Invoke-MxcFailedAdmission $testHost $root $runWorkloads }
            'ProcessIo' { Invoke-MxcProcessIo $testHost $root $runWorkloads }
            'TimedOutTree' { Invoke-MxcTimedOutTree $testHost $root $runWorkloads }
            'MxcMsBuild' { Invoke-MxcMsBuild $testHost $root $framework $runWorkloads }
            default {
                Invoke-MxcNetworkCase $testHost $root $Case $runWorkloads $PublicEndpoint $LanEndpoint $DnsSuffix $DnsIPv4 `
                    $PublicUdpEndpoint $PublicIPv6Endpoint
            }
        }
        $completed = $true
    } finally {
        try {
            [IO.Directory]::Delete($root, $true)
        } catch {
            if ($completed) { throw }
            Write-Warning "MXC validation fixture cleanup failed: $_"
        }
    }
}

$results = foreach ($case in $Cases) {
    Write-Host "`n=== $case ==="
    $blocked = switch ($case) {
        'PublicTcp' { if (-not $PublicEndpoint) { 'No controlled public TCP endpoint.' } }
        'PublicTcp6' {
            if (-not $PublicIPv6Endpoint -or -not [Net.Sockets.Socket]::OSSupportsIPv6) {
                'No controlled public IPv6 TCP endpoint or host IPv6 is unavailable.'
            }
        }
        'PublicUdp' { if (-not $PublicUdpEndpoint) { 'No controlled public UDP echo endpoint.' } }
        'LanTcp' { if (-not $LanEndpoint) { 'No controlled second-device LAN TCP endpoint.' } }
        'Dns' { if (-not $DnsSuffix -or -not $DnsIPv4) { 'No controlled wildcard DNS record.' } }
        'LoopbackTcp6' { if (-not [Net.Sockets.Socket]::OSSupportsIPv6) { 'Host IPv6 is unavailable.' } }
        'MxcMsBuild' {
            if (-not [IO.File]::Exists((Join-Path $framework 'MSBuild.exe')) -or
                    -not [IO.File]::Exists((Join-Path $framework 'csc.exe'))) {
                'Installed x64 .NET Framework MSBuild or C# compiler not found.'
            }
        }
    }
    if ($blocked) {
        [pscustomobject]@{ Case = $case; Status = 'BLOCKED'; Detail = $blocked }
        continue
    }
    try {
        Invoke-MxcValidationCase $case
        if ($Run -and $case -eq 'PublicUdp') {
            [pscustomobject]@{ Case = $case; Status = 'REVIEW'; Detail = 'Check the receiver log for the printed token.' }
        } else {
            $status = if ($Run) { 'PASS' } else { 'PROBE ONLY' }
            [pscustomobject]@{ Case = $case; Status = $status; Detail = '' }
        }
    } catch {
        [pscustomobject]@{ Case = $case; Status = 'FAIL'; Detail = $_.Exception.Message }
    }
}
if ($PassThru) { return $results }
$results | Format-Table -AutoSize -Wrap
if ($results.Status -contains 'FAIL') { exit 1 }
if ($results.Status -contains 'BLOCKED' -or $results.Status -contains 'REVIEW') { exit 2 }
exit 0
