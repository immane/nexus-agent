# Host-only helpers shared by the fixed MXC experiments.
function Get-MxcTestHost {
    param([string]$MxcExecutor)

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
    @{
        Executor = $executor.FullName
        Temp = $temp
        Windows = $windows
        LocalAppData = $localAppData
        PowerShell = $powershell
        PowerShellDirectory = $psDir
    }
}

function New-MxcTestPolicy {
    param($TestHost, [string]$Project, [string]$Workload, [string[]]$ExtraEnv = @())

    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($Workload))
    @{
        version = '1.0.0'
        containment = 'processcontainer'
        process = @{
            commandLine = '"' + $TestHost.PowerShell + '" -NoLogo -NoProfile -NonInteractive -EncodedCommand ' + $encoded
            cwd = $Project
            timeout = 30000
            inheritDefaultEnv = $false
            env = @(
                "SystemRoot=$($TestHost.Windows)"
                "LOCALAPPDATA=$($TestHost.LocalAppData)"
                "TEMP=$Project"
                "TMP=$Project"
                "NXA_MXC_POWERSHELL=$($TestHost.PowerShell)"
                "NXA_MXC_CHECKOUT=$Project"
                "NXA_MXC_WORKLOAD=$encoded"
                'NXA_MXC_PHASE=parent'
            ) + $ExtraEnv
        }
        filesystem = @{
            readwritePaths = @($Project)
            readonlyPaths = @($TestHost.PowerShellDirectory)
        }
        network = @{
            egress = @{ default = 'deny' }
            ingress = @{ default = 'deny'; hostLoopback = 'deny' }
        }
        # Permit Win32k for Windows PowerShell startup, not general UI privileges.
        ui = @{ disable = $false; clipboard = 'none'; injection = $false }
    }
}

function New-MxcTestRoot {
    param($TestHost)

    $root = Join-Path $TestHost.Temp ('nxa-mxc-probe-' + [Guid]::NewGuid().ToString('N'))
    if ([IO.Directory]::Exists($root) -or [IO.File]::Exists($root)) {
        throw 'The new MXC fixture path already exists.'
    }
    [void][IO.Directory]::CreateDirectory($root)
    $root
}

function Invoke-MxcTestExecutor {
    param($TestHost, [string]$Config, [switch]$Probe, [string]$StdinText)

    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $TestHost.Executor
    $start.Arguments = '--config "' + $Config + '"'
    if ($Probe) { $start.Arguments = '--probe ' + $start.Arguments }
    $start.WorkingDirectory = [IO.Path]::GetDirectoryName($Config)
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.RedirectStandardInput = $true
    $start.StandardOutputEncoding = [Text.Encoding]::UTF8
    $start.StandardErrorEncoding = [Text.Encoding]::UTF8
    $process = [Diagnostics.Process]::Start($start)
    try {
        # Outputs are limited to known fixed probes and their diagnostics.
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        if ($StdinText) { $process.StandardInput.Write($StdinText) }
        $process.StandardInput.Close()
        if (-not $process.WaitForExit(45000)) {
            throw 'MXC executor did not exit before the host watchdog.'
        }
        if (-not [Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($stdout, $stderr), 5000)) {
            throw 'MXC executor stdout/stderr did not reach EOF.'
        }
        @{
            ExitCode = $process.ExitCode
            Stdout = $stdout.Result
            Stderr = $stderr.Result
        }
    } finally {
        try {
            if (-not $process.HasExited) { $process.Kill() }
        } finally {
            $process.Dispose()
        }
    }
}

function Show-MxcTestOutput {
    param($Result)

    if ($Result.Stdout) { Write-Host ($Result.Stdout.TrimEnd()) }
    if ($Result.Stderr) { Write-Host ($Result.Stderr.TrimEnd()) }
}

function Write-MxcTestPolicy {
    param([string]$Config, $Policy)

    [IO.File]::WriteAllText($Config, ($Policy | ConvertTo-Json -Depth 8))
}

function Assert-MxcTestRequest {
    param($TestHost, [string]$Config, [switch]$RejectLpac, [switch]$RequireDeniedPaths)

    $reply = Invoke-MxcTestExecutor $TestHost $Config -Probe
    Show-MxcTestOutput $reply
    $result = $reply.Stdout | ConvertFrom-Json
    if ($RejectLpac) {
        if ($reply.ExitCode -eq 0 -or $result.tier -or $result.error -notmatch '\bLPAC\b') {
            throw 'Expected native MXC to reject the unsupported LPAC request.'
        }
    } elseif ($reply.ExitCode -ne 0 -or $result.tier -cne 'base-container' -or
        $result.needsDaclAugmentation -ne $false -or $result.error -or $result.warnings -or
        ($RequireDeniedPaths -and $result.probes.baseContainerSupportsDenyPaths -ne $true)) {
        throw 'MXC did not unambiguously accept the requested native policy without ACL changes.'
    }
}
