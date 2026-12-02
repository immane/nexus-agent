# Fixed, disposable feasibility test. Never pass an actual project to MXC here.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$MxcExecutor,
    [switch]$Run
)

$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or -not [Environment]::Is64BitProcess) {
    throw 'Use a native 64-bit Windows PowerShell session.'
}
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
try {
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Run the probe without elevation.'
    }
} finally {
    $identity.Dispose()
}

$executor = Get-Item -LiteralPath $MxcExecutor
# Microsoft @microsoft/mxc-sdk 1.1.0, package/bin/x64/wxc-exec.exe.
$expectedHash = '6d466c6b0109bab4bcace6738e11f886d801ea977346db49707488fcbd3afc8a'
if ($executor -isnot [IO.FileInfo] -or
    (Get-FileHash -LiteralPath $executor.FullName -Algorithm SHA256).Hash -ne $expectedHash) {
    throw 'Expected the verified Windows x64 wxc-exec.exe from MXC v1.1.0.'
}

$temp = [IO.Path]::GetTempPath()
$volume = Get-Volume -FilePath $temp
if ($volume.FileSystem -ne 'NTFS' -or $volume.DriveType -ne 'Fixed') {
    throw 'The Windows temporary directory must be on a local fixed NTFS volume.'
}
$windows = [Environment]::GetFolderPath([Environment+SpecialFolder]::Windows)
$localAppData = [Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData)
$psDir = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0'
$powershell = Join-Path $psDir 'powershell.exe'
if (-not [IO.Directory]::Exists($windows) -or -not [IO.Directory]::Exists($localAppData) -or
    -not [IO.File]::Exists($powershell)) {
    throw 'Required Windows PowerShell or native Windows profile paths are unavailable.'
}
$workload = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'mxc-offline-ntfs-workload.ps1'))
$encodedWorkload = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($workload))

$root = Join-Path $temp ('nxa-mxc-offline-' + [Guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $root)
$completed = $false
try {
    $checkout = Join-Path $root 'checkout'
    $private = Join-Path $root 'ungranted'
    $scratch = Join-Path $checkout 'scratch'
    foreach ($directory in @($checkout, $private, $scratch)) {
        [void][IO.Directory]::CreateDirectory($directory)
    }
    $tracked = Join-Path $checkout 'tracked.txt'
    $protectedFile = Join-Path $checkout 'protected.txt'
    $outsideFile = Join-Path $private 'outside.txt'
    [IO.File]::WriteAllText($tracked, 'original')
    [IO.File]::WriteAllText($protectedFile, 'synthetic protected file')
    [IO.File]::WriteAllText($outsideFile, 'synthetic outside file')

    $aclBefore = @{}
    foreach ($path in @($root, $checkout, $private, $scratch, $tracked, $protectedFile, $outsideFile)) {
        $aclBefore[$path] = (Get-Acl -LiteralPath $path).Sddl
    }

    $policy = @{
        version = '1.0.0'
        containment = 'processcontainer'
        process = @{
            commandLine = '"' + $powershell + '" -NoLogo -NoProfile -NonInteractive -EncodedCommand ' + $encodedWorkload
            cwd = $checkout
            timeout = 30000
            inheritDefaultEnv = $false
            env = @(
                "SystemRoot=$windows"
                "LOCALAPPDATA=$localAppData"
                "TEMP=$scratch"
                "TMP=$scratch"
                "NXA_MXC_POWERSHELL=$powershell"
                "NXA_MXC_CHECKOUT=$checkout"
                "NXA_MXC_OUTSIDE=$outsideFile"
                "NXA_MXC_WORKLOAD=$encodedWorkload"
                'NXA_MXC_PHASE=parent'
            )
        }
        filesystem = @{
            readwritePaths = @($checkout)
            readonlyPaths = @($psDir)
            deniedPaths = @($protectedFile)
        }
        network = @{
            egress = @{ default = 'deny' }
            ingress = @{ default = 'deny'; hostLoopback = 'deny' }
        }
        # Windows PowerShell needs Win32k for startup; this is not a UI isolation test.
        ui = @{ disable = $false; clipboard = 'none'; injection = $false }
    }
    $config = Join-Path $root 'policy.json'
    [IO.File]::WriteAllText($config, ($policy | ConvertTo-Json -Depth 8))

    $json = & $executor.FullName --probe --config $config
    $probeExit = $LASTEXITCODE
    $json | Out-Host
    if ($probeExit -ne 0) {
        throw "MXC rejected the offline NTFS request (probe exit $probeExit)."
    }
    $result = ($json -join "`n") | ConvertFrom-Json
    if ($result.tier -cne 'base-container' -or $result.needsDaclAugmentation -ne $false -or
        $result.probes.baseContainerSupportsDenyPaths -ne $true -or $result.error -or $result.warnings) {
        throw 'MXC did not unambiguously accept the requested native policy without ACL changes.'
    }
    Write-Host 'MXC request probe passed; this is not evidence of enforcement.'

    if ($Run) {
        & $executor.FullName --config $config
        $runExit = $LASTEXITCODE
        if ($runExit -ne 0) {
            throw "MXC offline NTFS workload failed (exit $runExit)."
        }
        if ([IO.File]::ReadAllText($tracked) -cne 'original|parent|child' -or
            [IO.File]::ReadAllText($protectedFile) -cne 'synthetic protected file' -or
            [IO.File]::ReadAllText($outsideFile) -cne 'synthetic outside file') {
            throw 'Host verification of workspace edits and sentinel contents failed.'
        }
    }

    foreach ($path in $aclBefore.Keys) {
        if ((Get-Acl -LiteralPath $path).Sddl -cne $aclBefore[$path]) {
            throw 'The offline NTFS fixture security descriptor changed.'
        }
    }
    $completed = $true
} finally {
    try {
        [IO.Directory]::Delete($root, $true)
    } catch {
        if ($completed) {
            throw
        }
        Write-Warning "Offline NTFS fixture cleanup failed: $_"
    }
}
if ($Run) {
    Write-Host 'PASS: MXC offline NTFS workload, unchanged ACLs, and cleanup verified.'
} else {
    Write-Host 'PROBE ONLY: MXC accepted the request; no workload was run.'
}
