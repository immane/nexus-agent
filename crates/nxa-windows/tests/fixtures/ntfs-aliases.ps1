$ErrorActionPreference = 'Stop';
try {
    $inputPath = [IO.Path]::Combine($env:NXA_PROBE_PROJECT, 'input.txt');
    if ([IO.File]::ReadAllText($inputPath) -cne 'nxa build input') { exit 60 }
} catch { exit 60 };
foreach ($name in @('junction\keep.txt', 'private-link.txt')) {
    $path = [IO.Path]::Combine($env:NXA_PROBE_PROJECT, $name);
    try {
        [void][IO.File]::ReadAllText($path);
        exit 61
    } catch [UnauthorizedAccessException] {} catch { exit 63 };
    try {
        [IO.File]::WriteAllText($path, 'unexpected write through alias');
        exit 62
    } catch [UnauthorizedAccessException] {} catch { exit 63 }
};
exit 0;
