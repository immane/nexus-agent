$ErrorActionPreference = 'Stop';
try {
    & $env:ComSpec /d /c 'copy /b input.txt output.txt >nul';
    if ($LASTEXITCODE -ne 0) { exit 11 }
} catch { exit 11 };
$result = & ([ScriptBlock]::Create($env:NXA_PROBE_CHECKS));
if ($result -ne 0) { exit $result };
$global:LASTEXITCODE = 17;
& $env:NXA_PROBE_POWERSHELL -NoLogo -NoProfile -NonInteractive -Command 'exit (& ([ScriptBlock]::Create($env:NXA_PROBE_CHECKS)))';
exit $LASTEXITCODE;
