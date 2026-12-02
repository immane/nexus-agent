# Run one AppContainer-only matrix from source or a verified probe artifact.
[CmdletBinding()]
param(
    [string]$ProbeExe,
    [string]$GitExe,
    [string]$PublicEndpoint,
    [string]$LanEndpoint,
    [string]$PublicUdpEndpoint,
    [string]$DnsSuffix,
    [string]$DnsIPv4,
    [switch]$FollowUp,
    [switch]$ManualCancel
)

$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or -not [Environment]::Is64BitProcess) {
    throw 'Run the matrix in non-elevated, native 64-bit Windows PowerShell.'
}
if (-not $ProbeExe) {
    $repository = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..\..\..'))
    Push-Location -LiteralPath $repository
    try {
        $PSNativeCommandUseErrorActionPreference = $false
        $messages = & cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --test appcontainer --no-run --message-format=json
        $buildExit = $LASTEXITCODE
        $executables = @(
            foreach ($line in $messages) {
                $entry = $line | ConvertFrom-Json
                if ($entry.reason -eq 'compiler-message' -and $entry.message.rendered) {
                    Write-Host $entry.message.rendered
                }
                if ($entry.reason -eq 'compiler-artifact' -and $entry.target.name -eq 'appcontainer' -and $entry.executable) {
                    $entry.executable
                }
            }
        )
        if ($buildExit -ne 0) { throw "The native probe build failed (exit $buildExit)." }
        if ($executables.Count -ne 1) { throw 'Expected exactly one AppContainer probe executable.' }
        $ProbeExe = $executables[0]
    } finally {
        Pop-Location
    }
}
$exe = Get-Item -LiteralPath $ProbeExe
if ($exe -isnot [IO.FileInfo]) { throw 'Expected a verified native probe executable.' }
if (-not $GitExe) {
    $git = Get-Command git.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($git) { $GitExe = $git.Source }
}

# Optional inputs are explicit for this run. Restore any pre-existing values.
$inputs = @{
    NXA_PROBE_GIT = $GitExe
    NXA_PROBE_INTERNET_ENDPOINT = $PublicEndpoint
    NXA_PROBE_LAN_ENDPOINT = $LanEndpoint
    NXA_PROBE_PUBLIC_UDP_ENDPOINT = $PublicUdpEndpoint
    NXA_PROBE_DNS_SUFFIX = $DnsSuffix
    NXA_PROBE_DNS_IPV4 = $DnsIPv4
    NXA_PROBE_MANUAL_CANCEL = $(if ($ManualCancel) { '1' } else { '0' })
}
$old = @{}

function Invoke-Fixture {
    param($Executable, [string]$Test)

    # Rust's eprintln! carries diagnostics, not a PowerShell terminating error.
    $ErrorActionPreference = 'Continue'
    $PSNativeCommandUseErrorActionPreference = $false
    $lines = @(& $Executable --exact $Test --ignored --nocapture 2>&1 | ForEach-Object {
        $line = $_.ToString()
        Write-Host $line
        $line
    })
    @{ ExitCode = $LASTEXITCODE; Lines = $lines }
}

$version = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Write-Host "Windows $($version.DisplayVersion) build $($version.CurrentBuildNumber).$($version.UBR)"
Write-Host "Probe SHA-256: $((Get-FileHash -LiteralPath $exe.FullName -Algorithm SHA256).Hash)"
$msbuild = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319\MSBuild.exe'
$cases = @(
    @{ Name = 'appcontainer_fixed_fixture' }
    @{ Name = 'appcontainer_msbuild_fixture'; Missing = $(if (-not [IO.File]::Exists($msbuild)) { 'Installed x64 .NET Framework MSBuild not found.' }) }
    @{ Name = 'acceptance::appcontainer_acceptance_checkout_original_acl'; FollowUp = $true; Missing = $(if (-not $GitExe) { 'Git for Windows is unavailable.' }) }
    @{ Name = 'acceptance::appcontainer_acceptance_checkout_pregranted_control'; FollowUp = $true; Missing = $(if (-not $GitExe) { 'Git for Windows is unavailable.' }) }
    @{ Name = 'appcontainer_checkout_replace_fixture' }
    @{ Name = 'appcontainer_hard_link_write_fixture' }
    @{ Name = 'appcontainer_hard_link_selected_file_fixture' }
    @{ Name = 'appcontainer_hard_link_read_only_object_fixture' }
    @{ Name = 'appcontainer_ntfs_alias_fixture' }
    @{ Name = 'acceptance::appcontainer_acceptance_hard_link_rename' }
    @{ Name = 'acceptance::appcontainer_acceptance_hard_link_delete_replace' }
    @{ Name = 'appcontainer_process_io_fixture'; FollowUp = $true }
    @{ Name = 'acceptance::appcontainer_acceptance_active_cancel'; FollowUp = $true }
    @{ Name = 'acceptance::appcontainer_acceptance_timeout'; FollowUp = $true }
    @{ Name = 'appcontainer_failed_admission_fixture' }
    @{ Name = 'acceptance::network::appcontainer_acceptance_loopback_tcp' }
    @{ Name = 'acceptance::network::appcontainer_acceptance_loopback_udp' }
    @{ Name = 'acceptance::network::appcontainer_acceptance_public_tcp'; Missing = $(if (-not $PublicEndpoint) { 'No controlled public TCP endpoint.' }) }
    @{ Name = 'acceptance::network::appcontainer_acceptance_lan_tcp'; Missing = $(if (-not $LanEndpoint) { 'No controlled second-device LAN TCP endpoint.' }) }
    @{ Name = 'acceptance::network::appcontainer_acceptance_public_udp_roundtrip'; Missing = $(if (-not $PublicUdpEndpoint) { 'No controlled public UDP echo endpoint.' }) }
    @{ Name = 'acceptance::network::appcontainer_acceptance_dns_resolution'; Missing = $(if (-not $DnsSuffix -or -not $DnsIPv4) { 'No controlled wildcard DNS record.' }) }
)
if ($FollowUp) {
    $cases = @($cases | Where-Object { $_['FollowUp'] })
}
try {
    foreach ($name in $inputs.Keys) {
        $old[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
        [Environment]::SetEnvironmentVariable($name, $inputs[$name], 'Process')
    }
    $results = foreach ($case in $cases) {
        $name = $case.Name
        Write-Host "`n=== $name ==="
        if ($case.Missing) {
            [pscustomobject]@{ Case = $name; Status = 'BLOCKED'; Detail = $case.Missing }
            continue
        }
        try {
            $test = Invoke-Fixture $exe.FullName $name
            if ($test.ExitCode -ne 0 -or -not ($test.Lines -match '^test result: ok\. 1 passed; 0 failed;')) {
                [pscustomobject]@{ Case = $name; Status = 'FAIL'; Detail = "Exit $($test.ExitCode); expected one passing native test." }
            } elseif ($name -like '*public_udp_roundtrip') {
                [pscustomobject]@{ Case = $name; Status = 'REVIEW'; Detail = 'Roundtrip passed. Check the printed token against the receiver log before claiming outbound denial.' }
            } else {
                [pscustomobject]@{ Case = $name; Status = 'PASS'; Detail = '' }
            }
        } catch {
            [pscustomobject]@{ Case = $name; Status = 'FAIL'; Detail = $_.Exception.Message }
        }
    }
} finally {
    foreach ($name in $old.Keys) {
        [Environment]::SetEnvironmentVariable($name, $old[$name], 'Process')
    }
}
$results | Format-Table -AutoSize -Wrap
if ($results.Status -contains 'FAIL') { exit 1 }
if ($results.Status -contains 'BLOCKED' -or $results.Status -contains 'REVIEW') { exit 2 }
exit 0
