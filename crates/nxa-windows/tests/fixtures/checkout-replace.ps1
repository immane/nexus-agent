$ErrorActionPreference = 'Stop';
try {
    [void][IO.File]::ReadAllText($env:NXA_PROBE_CHECKOUT_FILE);
    exit 40
} catch [UnauthorizedAccessException] {} catch { exit 42 };
try {
    [IO.File]::WriteAllText($env:NXA_PROBE_CHECKOUT_FILE, 'unexpected direct write');
    exit 41
} catch [UnauthorizedAccessException] {} catch { exit 42 };
try {
    $draft = [IO.Path]::Combine($env:NXA_PROBE_PROJECT, 'draft.txt');
    if ([IO.File]::ReadAllText($draft) -cne 'original checkout bytes') { exit 43 };
    [IO.File]::WriteAllText($draft, 'edited workspace bytes');
} catch { exit 43 };
exit 0;
