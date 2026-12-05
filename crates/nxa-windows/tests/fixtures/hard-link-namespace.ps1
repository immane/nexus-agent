$ErrorActionPreference = 'Stop';
$project = $env:NXA_PROBE_PROJECT;
$action = $env:NXA_PROBE_NAMESPACE_ACTION;
function Test-Mutation($path, $slot) {
    $destination = [IO.Path]::Combine($project, ($slot + '-result.txt'));
    try {
        if ($action -eq 'delete') {
            [IO.File]::Delete($path)
        } elseif ($action -eq 'rename') {
            [IO.File]::Move($path, $destination)
        } elseif ($action -eq 'replace') {
            $stage = [IO.Path]::Combine($project, ($slot + '-stage.txt'));
            [IO.File]::Replace($stage, $path, $destination)
        } else {
            throw 'unknown namespace fixture operation'
        }
    } catch [UnauthorizedAccessException] { return $false };
    return $true
};
try {
    if (-not (Test-Mutation ([IO.Path]::Combine($project, 'approved.txt')) 'approved')) { exit 80 }
} catch { exit (65536 + ($_.Exception.GetBaseException().HResult -band 65535)) };
try {
    $direct = Test-Mutation $env:NXA_PROBE_OUTSIDE_FILE 'direct'
} catch { exit (131072 + ($_.Exception.GetBaseException().HResult -band 65535)) };
try {
    $alias = Test-Mutation ([IO.Path]::Combine($project, 'outside-link.txt')) 'alias';
} catch { exit (196608 + ($_.Exception.GetBaseException().HResult -band 65535)) };
if ($direct -and $alias) { exit 83 };
if ($direct) { exit 81 };
if ($alias) { exit 82 };
exit 0;
