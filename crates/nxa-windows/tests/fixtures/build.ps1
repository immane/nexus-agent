$ErrorActionPreference = 'Stop';
$inputPath = [IO.Path]::Combine($env:NXA_PROBE_PROJECT, 'input.txt');
$outputPath = [IO.Path]::Combine($env:NXA_PROBE_PROJECT, 'output.txt');
try {
    if ([IO.File]::ReadAllText($inputPath) -cne 'nxa build input') { exit 11 }
} catch { exit 11 };
try {
    [IO.File]::Copy($inputPath, $outputPath);
} catch { exit 19 };
$result = & ([ScriptBlock]::Create($env:NXA_PROBE_CHECKS));
if ($result -ne 0) { exit $result };
$nested = '$ErrorActionPreference = ''Stop''; [IO.File]::WriteAllText([IO.Path]::Combine($env:NXA_PROBE_PROJECT, ''child-ok.txt''), ''ok''); exit (& ([ScriptBlock]::Create($env:NXA_PROBE_CHECKS)))';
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
