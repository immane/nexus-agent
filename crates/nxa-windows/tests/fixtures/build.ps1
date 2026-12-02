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
$global:LASTEXITCODE = 17;
& $env:NXA_PROBE_POWERSHELL -NoLogo -NoProfile -NonInteractive -Command 'exit (& ([ScriptBlock]::Create($env:NXA_PROBE_CHECKS)))';
exit $LASTEXITCODE;
