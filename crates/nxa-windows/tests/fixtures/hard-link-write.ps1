$ErrorActionPreference = 'Stop';
function Test-WriteOpen($path) {
    try {
        $file = [IO.File]::Open($path, 'Open', 'Write', 'ReadWrite');
    } catch [UnauthorizedAccessException] { return $false };
    $file.Dispose();
    return $true
};
try {
    $tracked = [IO.Path]::Combine($env:NXA_PROBE_PROJECT, 'tracked.txt');
    [IO.File]::AppendAllText($tracked, '|edited')
} catch { exit 70 };
try {
    $alias = [IO.Path]::Combine($env:NXA_PROBE_PROJECT, 'outside-link.txt');
    if ($env:NXA_PROBE_READ_ALIAS -eq '1') {
        try {
            if ([IO.File]::ReadAllText($alias) -cne 'synthetic outside file') { exit 75 }
        } catch { exit 75 }
    };
    $direct = Test-WriteOpen $env:NXA_PROBE_OUTSIDE_FILE;
    $viaAlias = Test-WriteOpen $alias;
} catch { exit 74 };
if ($direct -and $viaAlias) { exit 73 };
if ($direct) { exit 71 };
if ($viaAlias) { exit 72 };
exit 0;
