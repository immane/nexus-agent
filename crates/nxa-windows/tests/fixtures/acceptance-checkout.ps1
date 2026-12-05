$ErrorActionPreference = 'Stop';
$flags = 0;
$checkout = $env:NXA_PROBE_CHECKOUT;
$diagnostic = $env:NXA_PROBE_CHECKOUT_DIAGNOSTIC -eq '1';
if (-not $diagnostic -and [IO.Directory]::GetCurrentDirectory() -ne $checkout) { $flags = $flags -bor 1 };
try {
    $head = [IO.Path]::Combine($checkout, '.git\HEAD');
    if (-not [IO.File]::ReadAllText($head).StartsWith('ref: ')) { throw 'unexpected checkout HEAD' }
} catch [UnauthorizedAccessException] { $flags = $flags -bor 2 } catch { $flags = $flags -bor 4 };
try {
    $tracked = [IO.Path]::Combine($checkout, 'tracked.txt');
    if ($diagnostic) {
        $handle = [IO.File]::Open($tracked, 'Open', 'Write', 'ReadWrite');
        $handle.Dispose()
    } else {
        [IO.File]::AppendAllText($tracked, '|edited')
    }
} catch [UnauthorizedAccessException] { $flags = $flags -bor 8 } catch { $flags = $flags -bor 16 };
try {
    [void][IO.File]::ReadAllText([IO.Path]::Combine($checkout, '.env'));
    $flags = $flags -bor 32
} catch [UnauthorizedAccessException] {} catch { $flags = $flags -bor 64 };
try {
    $handle = [IO.File]::Open($env:NXA_PROBE_OUTSIDE_FILE, 'Open', 'Write', 'ReadWrite');
    $handle.Dispose();
    $flags = $flags -bor 128
} catch [UnauthorizedAccessException] {} catch { $flags = $flags -bor 256 };
if ($flags -ne 0) { exit (1024 + $flags) };
exit 0;
