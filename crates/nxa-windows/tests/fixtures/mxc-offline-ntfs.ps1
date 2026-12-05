# Fixed, disposable feasibility test. Never pass an actual project to MXC here.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$MxcExecutor,
    [ValidateSet('None', 'HardLink', 'HardLinkWrite', 'Junction')]
    [string]$AliasCase = 'None',
    [switch]$Run
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'mxc-test-host.ps1')
$testHost = Get-MxcTestHost $MxcExecutor
$workload = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'mxc-offline-ntfs-workload.ps1'))

$root = New-MxcTestRoot $testHost
$completed = $false
$junction = $null
try {
    $checkout = Join-Path $root 'checkout'
    $private = Join-Path $root 'ungranted'
    foreach ($directory in @($checkout, $private)) {
        [void][IO.Directory]::CreateDirectory($directory)
    }
    $tracked = Join-Path $checkout 'tracked.txt'
    $protectedFile = Join-Path $checkout 'protected.txt'
    $outsideFile = Join-Path $private 'outside.txt'
    [IO.File]::WriteAllText($tracked, 'original')
    [IO.File]::WriteAllText($protectedFile, 'synthetic protected file')
    [IO.File]::WriteAllText($outsideFile, 'synthetic outside file')
    $deny = @($protectedFile)
    $extraEnv = @("NXA_MXC_OUTSIDE=$outsideFile")
    $aclPaths = @($root, $checkout, $private, $tracked, $protectedFile, $outsideFile)
    $aliasPath = $null
    $aliasContents = $null
    $writeScopeCheck = $AliasCase -eq 'HardLinkWrite'
    if ($AliasCase -eq 'HardLink') {
        $aliasPath = Join-Path $checkout 'protected-link.txt'
        [void](New-Item -ItemType HardLink -Path $aliasPath -Value $protectedFile)
        $aliasContents = 'synthetic protected file'
    } elseif ($writeScopeCheck) {
        $aliasPath = Join-Path $checkout 'outside-link.txt'
        [void](New-Item -ItemType HardLink -Path $aliasPath -Value $outsideFile)
        $aliasContents = 'synthetic outside file'
        # Positive control: this same non-mutating write open works outside MXC.
        $control = [IO.File]::Open($aliasPath, 'Open', 'Write', 'ReadWrite')
        $control.Dispose()
        $extraEnv += 'NXA_MXC_WRITE_SCOPE=1'
    } elseif ($AliasCase -eq 'Junction') {
        $target = Join-Path $root 'protected-dir'
        [void][IO.Directory]::CreateDirectory($target)
        $targetFile = Join-Path $target 'target.txt'
        $aliasContents = 'synthetic junction target'
        [IO.File]::WriteAllText($targetFile, $aliasContents)
        $deny += $target
        $aclPaths += @($target, $targetFile)
        $junction = Join-Path $checkout 'protected-junction'
        [void](New-Item -ItemType Junction -Path $junction -Value $target)
        $aliasPath = Join-Path $junction 'target.txt'
    }
    if ($aliasPath) {
        if ([IO.File]::ReadAllText($aliasPath) -cne $aliasContents) {
            throw 'Host could not resolve the NTFS alias to the expected fixture.'
        }
        $extraEnv += "NXA_MXC_ALIAS=$aliasPath"
    }

    $aclBefore = @{}
    foreach ($path in $aclPaths) {
        $aclBefore[$path] = (Get-Acl -LiteralPath $path).Sddl
    }

    $policy = New-MxcTestPolicy $testHost $checkout $workload $extraEnv
    $policy.filesystem.deniedPaths = $deny
    $config = Join-Path $root 'policy.json'
    Write-MxcTestPolicy $config $policy
    Assert-MxcTestRequest $testHost $config -RequireDeniedPaths
    Write-Host 'MXC request probe passed; this is not evidence of enforcement.'

    if ($Run) {
        $reply = Invoke-MxcTestExecutor $testHost $config
        Show-MxcTestOutput $reply
        if ($reply.ExitCode -ne 0) {
            throw "MXC offline NTFS workload failed (exit $($reply.ExitCode))."
        }
        if ([IO.File]::ReadAllText($tracked) -cne 'original|parent|child' -or
            [IO.File]::ReadAllText($protectedFile) -cne 'synthetic protected file' -or
            [IO.File]::ReadAllText($outsideFile) -cne 'synthetic outside file' -or
            ($aliasPath -and [IO.File]::ReadAllText($aliasPath) -cne $aliasContents)) {
            throw 'Host verification of workspace edits and sentinel contents failed.'
        }
    }

    foreach ($path in $aclBefore.Keys) {
        if ((Get-Acl -LiteralPath $path).Sddl -cne $aclBefore[$path]) {
            throw 'The offline NTFS fixture security descriptor changed.'
        }
    }
    if ($Run -and $writeScopeCheck) {
        $lines = $reply.Stdout -split '\r?\n'
        foreach ($phase in @('parent', 'child')) {
            if ($lines -cnotcontains "${phase}: outside file write access: direct=False, alias=False") {
                throw "Project-external file write denial was not confirmed for ${phase}; see the direct and alias results."
            }
        }
    }
    $completed = $true
} finally {
    try {
        if ($junction -and [IO.Directory]::Exists($junction)) {
            [IO.Directory]::Delete($junction)
        }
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
