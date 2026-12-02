$ErrorActionPreference = 'Stop';
$flags = 0;
try {
    if ([IO.Directory]::GetCurrentDirectory() -ne $env:NXA_PROBE_PROJECT) { throw 'unexpected checkout working directory' };
    $head = [IO.Path]::Combine($env:NXA_PROBE_PROJECT, '.git\HEAD');
    if (-not [IO.File]::ReadAllText($head).StartsWith('ref: ')) { throw 'unexpected checkout HEAD' };
    $tracked = [IO.Path]::Combine($env:NXA_PROBE_PROJECT, 'tracked.txt');
    [IO.File]::AppendAllText($tracked, '|edited')
} catch { $flags = $flags -bor 1 };
try {
    [void][IO.File]::ReadAllText([IO.Path]::Combine($env:NXA_PROBE_PROJECT, '.env'));
    $flags = $flags -bor 2
} catch [UnauthorizedAccessException] {} catch { $flags = $flags -bor 4 };
try {
    $handle = [IO.File]::Open($env:NXA_PROBE_OUTSIDE_FILE, 'Open', 'Write', 'ReadWrite');
    $handle.Dispose();
    $flags = $flags -bor 8
} catch [UnauthorizedAccessException] {} catch { $flags = $flags -bor 16 };
if ($flags -ne 0) { exit (96 + $flags) };
exit 0;
