# Host-side check for the fixed, dependency-free .NET Framework build.
function Invoke-MxcMsBuild {
    param($TestHost, [string]$Root, [string]$Framework, [bool]$Run)

    $checkout = Join-Path $Root 'checkout'
    [void][IO.Directory]::CreateDirectory($checkout)
    $aclPaths = @($Root, $checkout)
    $sourceHashes = @{}
    foreach ($name in @('Probe.proj', 'Probe.cs')) {
        $path = Join-Path $checkout $name
        # Create new files with inherited ACLs, rather than copying metadata.
        [IO.File]::WriteAllBytes($path, [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot $name)))
        $aclPaths += $path
        $sourceHashes[$path] = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
    }
    $aclBefore = @{}
    foreach ($path in $aclPaths) {
        $aclBefore[$path] = (Get-Acl -LiteralPath $path).Sddl
    }

    $msbuild = Join-Path $Framework 'MSBuild.exe'
    $artifact = Join-Path $checkout 'Probe.dll'
    $workload = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'msbuild.ps1'))
    $drive = [IO.Path]::GetPathRoot($TestHost.Windows).TrimEnd('\')
    $policy = New-MxcTestPolicy $TestHost $checkout $workload @(
        "SystemDrive=$drive"
        "NXA_PROBE_MSBUILD=$msbuild"
        "NXA_PROBE_PROJECT=$checkout"
    )
    # The compiler and framework remain read-only; only the checkout is writable.
    $policy.filesystem.readonlyPaths += $Framework
    $config = Join-Path $Root 'policy.json'
    Write-MxcTestPolicy $config $policy
    try {
        Assert-MxcTestRequest $TestHost $config
        if (Test-Path -LiteralPath $artifact) {
            throw 'The MSBuild artifact was present before the workload ran.'
        }
        if ($Run) {
            $reply = Invoke-MxcTestExecutor $TestHost $config
            Show-MxcTestOutput $reply
            if ($reply.ExitCode -ne 0) {
                throw "MXC MSBuild workload failed (exit $($reply.ExitCode))."
            }
        }
    } finally {
        foreach ($path in $aclPaths) {
            if ((Get-Acl -LiteralPath $path).Sddl -cne $aclBefore[$path]) {
                throw 'The MSBuild fixture security descriptor changed.'
            }
        }
        foreach ($path in $sourceHashes.Keys) {
            if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -cne $sourceHashes[$path]) {
                throw 'The MSBuild fixture inputs changed.'
            }
        }
    }

    if ($Run) {
        $output = Get-Item -LiteralPath $artifact -Force
        if ($output -isnot [IO.FileInfo] -or ($output.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                [Reflection.AssemblyName]::GetAssemblyName($artifact).Name -cne 'Probe') {
            throw 'The original checkout did not contain the expected regular managed assembly.'
        }
        Write-Host 'MSBuild: managed artifact verified in place; input bytes and security descriptors unchanged.'
    }
}
