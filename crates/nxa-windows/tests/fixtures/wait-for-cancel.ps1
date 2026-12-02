$ErrorActionPreference = 'Stop';
$nested = '$ErrorActionPreference = ''Stop''; $pending = $env:NXA_PROBE_READY + ''.pending''; [IO.File]::WriteAllText($pending, ''ready''); [IO.File]::Move($pending, $env:NXA_PROBE_READY); Start-Sleep -Seconds 120';
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($nested));
$start = New-Object Diagnostics.ProcessStartInfo;
$start.FileName = $env:NXA_PROBE_POWERSHELL;
$start.Arguments = '-NoLogo -NoProfile -NonInteractive -EncodedCommand ' + $encoded;
$start.UseShellExecute = $false;
$start.WorkingDirectory = $env:NXA_PROBE_PROJECT;
try {
    $child = [Diagnostics.Process]::Start($start);
    $child.WaitForExit();
    $code = $child.ExitCode;
    $child.Dispose();
} catch { exit 17 };
exit $code;
