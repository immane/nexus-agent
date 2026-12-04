# Native probe or one of the fixed Windows launch fixture groups.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$MxcExecutor,
    [switch]$LaunchSmoke,
    [switch]$LaunchLifecycle,
    [switch]$HostExec,
    [switch]$PrivateStaging,
    [switch]$Protection,
    [switch]$RuntimeApproval,
    [switch]$NetworkMapping,
    [switch]$ExecutorBinding,
    [switch]$ComponentLayout
)

$ErrorActionPreference = 'Stop'
if (@($LaunchSmoke, $LaunchLifecycle, $HostExec, $PrivateStaging, $Protection, $RuntimeApproval, $NetworkMapping, $ExecutorBinding, $ComponentLayout).Where({ $_ }).Count -gt 1) {
    throw 'Select one launch fixture group.'
}
. (Join-Path $PSScriptRoot 'mxc-test-host.ps1')
$executor = Get-Item -LiteralPath $MxcExecutor
if ($executor -isnot [IO.FileInfo]) { throw 'Expected a verified MXC executor file.' }
if ($ComponentLayout) {
    $expected = @('LICENSE.md', 'manifest.json', 'wxc-exec.exe')
    $entries = @(Get-ChildItem -LiteralPath $executor.DirectoryName -Force)
    if ($executor.Name -cne 'wxc-exec.exe' -or $entries.Count -ne $expected.Count) {
        throw 'Expected the three files from the extracted nxa MXC component ZIP.'
    }
    foreach ($entry in $entries) {
        if ($entry -isnot [IO.FileInfo] -or
            ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            $entry.Name -cnotin $expected) {
            throw 'The nxa MXC component directory contains an unexpected entry.'
        }
    }
}
# Keep the executor protected in the legacy fixtures. The binding batch
# and the component-layout run exercise the Rust path without an outer lock.
$held = $null
if (-not ($ExecutorBinding -or $ComponentLayout)) {
    $held = [IO.File]::Open($executor.FullName, 'Open', 'Read', 'Read')
}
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
        if ($LaunchSmoke) {
            $checkout = Join-Path $root 'launch-checkout'
            [void][IO.Directory]::CreateDirectory($checkout)
            $tracked = Join-Path $checkout 'tracked.txt'
            $protected = Join-Path $checkout 'protected.txt'
            [IO.File]::WriteAllText($tracked, 'original')
            [IO.File]::WriteAllText($protected, 'synthetic sentinel')
            $before = @{}
            foreach ($path in @($root, $checkout, $tracked, $protected)) {
                $before[$path] = (Get-Acl -LiteralPath $path).Sddl
            }
            Write-Host 'Launch smoke: the verified MXC executor may emit required host lifecycle diagnostics.'
            try {
                & cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --lib same_locked_request_launch_smoke -- --ignored --nocapture
                if ($LASTEXITCODE -ne 0) { throw 'The native MXC launch smoke failed.' }
            } finally {
                foreach ($path in $before.Keys) {
                    if ((Get-Acl -LiteralPath $path).Sddl -cne $before[$path]) {
                        throw 'The MXC launch smoke changed a fixture security descriptor.'
                    }
                }
                Write-Host 'Launch smoke: original security descriptors unchanged.'
            }
        } elseif ($LaunchLifecycle) {
            Write-Host 'Launch lifecycle: the verified MXC executor may emit required host lifecycle diagnostics.'
            & cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --lib mxc::launcher::lifecycle:: -- --ignored --nocapture --test-threads=1
            if ($LASTEXITCODE -ne 0) { throw 'The native MXC launch lifecycle batch failed.' }
        } elseif ($Protection) {
            Write-Host 'Windows protection inventory: the verified MXC executor may emit required host lifecycle diagnostics.'
            & cargo test -p nxa-windows --target x86_64-pc-windows-msvc --features mxc-internal --locked --lib mxc::launcher::protection::tests:: -- --ignored --nocapture --test-threads=1
            $protectionCode = $LASTEXITCODE
            & cargo test -p nxa-tools --target x86_64-pc-windows-msvc --features windows-exec-internal --locked --test behavior windows_exec::approved_call_launches_and_reports_bounded_output -- --ignored --nocapture --test-threads=1
            if ($LASTEXITCODE -ne 0 -or $protectionCode -ne 0) {
                throw 'The Windows protection inventory batch failed.'
            }
        } elseif ($RuntimeApproval) {
            Write-Host 'Runtime authorization (strict, workspace Auto and Read only): the verified MXC executor may emit required host lifecycle diagnostics.'
            & cargo test -p nxa-tools --target x86_64-pc-windows-msvc --features windows-exec-internal --locked --test behavior windows_runtime_exec:: -- --ignored --nocapture --test-threads=1
            if ($LASTEXITCODE -ne 0) { throw 'The native Runtime/MXC authorization batch failed.' }
        } elseif ($NetworkMapping) {
            Write-Host 'Internal MXC network mapping: tests use only a disposable local loopback listener.'
            & cargo test -p nxa-tools --target x86_64-pc-windows-msvc --features windows-exec-internal --locked --test behavior windows_network_exec:: -- --ignored --nocapture --test-threads=1
            if ($LASTEXITCODE -ne 0) { throw 'The native MXC network mapping batch failed.' }
        } elseif ($ExecutorBinding -or $ComponentLayout) {
            if ($ComponentLayout) {
                Write-Host 'MXC component layout: only the image, license and manifest are present; the executor may emit required host lifecycle diagnostics.'
            } else {
                Write-Host 'MXC executor binding: Rust verifies and holds the pinned executor before launch.'
                & cargo test -p nxa-windows --target x86_64-pc-windows-msvc --features mxc-internal --locked --lib mxc::launcher::executor::tests:: -- --ignored --nocapture --test-threads=1
                if ($LASTEXITCODE -ne 0) { throw 'The native MXC executor binding tests failed.' }
            }
            & cargo test -p nxa-tools --target x86_64-pc-windows-msvc --features windows-exec-internal --locked --test behavior windows_exec::approved_call_launches_and_reports_bounded_output -- --ignored --nocapture --test-threads=1
            if ($LASTEXITCODE -ne 0) { throw 'Launch with the Rust-verified MXC executor failed.' }
        } elseif ($HostExec -or $PrivateStaging) {
            Write-Host 'Internal host_exec: the verified MXC executor may emit required host lifecycle diagnostics.'
            $stagingCode = 0
            if ($PrivateStaging) {
                & cargo test -p nxa-windows --target x86_64-pc-windows-msvc --features mxc-internal --locked --lib mxc::launcher::internal::tests::private_stage_ -- --ignored --nocapture --test-threads=1
                $stagingCode = $LASTEXITCODE
            }
            & cargo test -p nxa-tools --target x86_64-pc-windows-msvc --features windows-exec-internal --locked --test behavior windows_exec:: -- --ignored --nocapture --test-threads=1
            if ($LASTEXITCODE -ne 0 -or $stagingCode -ne 0) {
                throw 'The native Windows private staging or host_exec fixture batch failed.'
            }
        } else {
            & cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --lib mxc::
            if ($LASTEXITCODE -ne 0) { throw 'The native MXC argument or request tests failed.' }
            & cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --test mxc_probe -- --ignored --nocapture
            if ($LASTEXITCODE -ne 0) { throw 'The native MXC admission fixture failed.' }
        }
    } finally {
        foreach ($name in $previous.Keys) {
            [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process')
        }
        [IO.Directory]::Delete($root, $true)
    }
} finally {
    if ($held) { $held.Dispose() }
}
