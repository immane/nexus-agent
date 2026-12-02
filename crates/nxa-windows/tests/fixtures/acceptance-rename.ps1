$ErrorActionPreference = 'Stop';
$project = $env:NXA_PROBE_PROJECT;
try {
    [IO.File]::Move([IO.Path]::Combine($project, 'approved.txt'), [IO.Path]::Combine($project, 'approved-result.txt'))
} catch { exit 95 };
if ($env:NXA_PROBE_READABLE -eq '1') {
    try {
        if ([IO.File]::ReadAllText($env:NXA_PROBE_RENAME_FROM) -cne 'namespace fixture original') { exit 96 }
    } catch { exit 96 }
};
try {
    [IO.File]::Move($env:NXA_PROBE_RENAME_FROM, [IO.Path]::Combine($project, 'rename-result.txt'));
    exit 94
} catch [UnauthorizedAccessException] {
    exit 0
} catch {
    $code = $_.Exception.GetBaseException().HResult -band 65535;
    if ($code -eq 2 -or $code -eq 3) { exit 2 };
    exit (65536 + $code)
};
