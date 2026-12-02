$ErrorActionPreference = 'Stop';
& $env:NXA_PROBE_POWERSHELL -NoLogo -NoProfile -NonInteractive -Command '$ErrorActionPreference = ''Stop''; $pending = $env:NXA_PROBE_READY + ''.pending''; [IO.File]::WriteAllText($pending, ''ready''); [IO.File]::Move($pending, $env:NXA_PROBE_READY); Start-Sleep -Seconds 120';
exit $LASTEXITCODE;
