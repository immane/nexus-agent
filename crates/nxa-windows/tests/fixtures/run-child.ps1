$ErrorActionPreference = 'Stop';
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($env:NXA_PROBE_CHILD_SCRIPT));
$start = New-Object Diagnostics.ProcessStartInfo;
$start.FileName = $env:NXA_PROBE_POWERSHELL;
$start.Arguments = '-NoLogo -NoProfile -NonInteractive -EncodedCommand ' + $encoded;
$start.UseShellExecute = $false;
$start.WorkingDirectory = $env:NXA_PROBE_PROJECT;
try {
    $child = [Diagnostics.Process]::Start($start);
    try {
        $child.WaitForExit();
        exit $child.ExitCode
    } finally { $child.Dispose() }
} catch { exit 17 };
