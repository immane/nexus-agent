# One native run of the fixed MXC Beta validation fixtures.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$MxcExecutor,
    [string]$PublicEndpoint,
    [string]$LanEndpoint,
    [string]$DnsSuffix,
    [string]$DnsIPv4,
    [string]$PublicUdpEndpoint,
    [string]$PublicIPv6Endpoint,
    [switch]$Run
)

$ErrorActionPreference = 'Stop'
if (-not $Run) { throw 'Pass -Run to execute the fixed Windows Beta validation matrix.' }

function Invoke-BetaMatrixGroup {
    param([string]$Script, [hashtable]$Arguments)

    try {
        $rows = @(& (Join-Path $PSScriptRoot $Script) @Arguments -PassThru -Run)
        foreach ($case in $Arguments.Cases) {
            $reported = @($rows | Where-Object { $_.Case -ceq $case })
            if ($reported.Count -ne 1 -or $reported[0].Status -cnotin @('PASS', 'FAIL', 'BLOCKED', 'REVIEW')) {
                throw 'The fixture group did not return exactly one terminal result per requested case.'
            }
        }
        return $rows
    } catch {
        foreach ($case in $Arguments.Cases) {
            [pscustomobject]@{ Case = $case; Status = 'FAIL'; Detail = $_.Exception.Message }
        }
    }
}

$validation = @{
    MxcExecutor = $MxcExecutor
    Cases = @('Ntfs', 'Junction', 'MxcMsBuild', 'FailedAdmission', 'TimedOutTree',
        'LoopbackTcp4', 'LoopbackTcp6', 'LoopbackUdp4', 'PublicTcp', 'LanTcp', 'Dns', 'PublicUdp', 'PublicTcp6')
    PublicEndpoint = $PublicEndpoint
    LanEndpoint = $LanEndpoint
    DnsSuffix = $DnsSuffix
    DnsIPv4 = $DnsIPv4
    PublicUdpEndpoint = $PublicUdpEndpoint
    PublicIPv6Endpoint = $PublicIPv6Endpoint
}
$stdio = @{
    MxcExecutor = $MxcExecutor
    Cases = @('HostRaw', 'MxcRaw', 'MxcForegroundExit', 'MxcActiveCancel')
}

$results = @(Invoke-BetaMatrixGroup 'mxc-validation.ps1' $validation)
if (Get-Command rustc.exe -CommandType Application -ErrorAction SilentlyContinue) {
    $results += @(Invoke-BetaMatrixGroup 'mxc-beta-stdio.ps1' $stdio)
} else {
    foreach ($case in $stdio.Cases) {
        $results += [pscustomobject]@{ Case = $case; Status = 'BLOCKED'; Detail = 'Existing native MSVC Rust toolchain not found.' }
    }
}

Write-Host "`n=== Windows Beta MXC matrix ==="
$results | Format-Table -AutoSize -Wrap
if ($results.Status -contains 'FAIL') { exit 1 }
if ($results.Status -contains 'BLOCKED' -or $results.Status -contains 'REVIEW') { exit 2 }
exit 0
