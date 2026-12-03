# Native probe-only validation of the Rust launch boundary.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$MxcExecutor
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'mxc-test-host.ps1')
$executor = Get-Item -LiteralPath $MxcExecutor
if ($executor -isnot [IO.FileInfo]) { throw 'Expected a verified MXC executor file.' }
# Keep the same file protected against write and delete while the hash is
# verified and the probe-only fixture runs. Use a trusted installation path.
$held = [IO.File]::Open($executor.FullName, 'Open', 'Read', 'Read')
try {
    $testHost = Get-MxcTestHost $executor.FullName
    $root = New-MxcTestRoot $testHost
    $inputs = @{
        NXA_MXC_PROBE_EXECUTOR = $testHost.Executor
        NXA_MXC_PROBE_ROOT = $root
        NXA_MXC_PROBE_WINDOWS = $testHost.Windows
        NXA_MXC_PROBE_LOCALAPPDATA = $testHost.LocalAppData
        NXA_MXC_PROBE_POWERSHELL = $testHost.PowerShell
        NXA_MXC_PROBE_POWERSHELL_DIR = $testHost.PowerShellDirectory
    }
    $previous = @{}
    try {
        foreach ($name in $inputs.Keys) {
            $previous[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
            [Environment]::SetEnvironmentVariable($name, $inputs[$name], 'Process')
        }
        & cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --lib mxc::
        if ($LASTEXITCODE -ne 0) { throw 'The native MXC argument or request tests failed.' }
        & cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --test mxc_probe -- --ignored --nocapture
        if ($LASTEXITCODE -ne 0) { throw 'The native MXC admission fixture failed.' }
    } finally {
        foreach ($name in $previous.Keys) {
            [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process')
        }
        [IO.Directory]::Delete($root, $true)
    }
} finally {
    $held.Dispose()
}
