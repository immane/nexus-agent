$ErrorActionPreference = 'Stop';
$project = $env:NXA_PROBE_PROJECT;
$lock = [IO.File]::Open([IO.Path]::Combine($project, 'held.txt'), 'CreateNew', 'Write', 'None');
try {
    $pending = [IO.Path]::Combine($project, 'lock-ready.pending');
    [IO.File]::WriteAllText($pending, 'ready');
    [IO.File]::Move($pending, [IO.Path]::Combine($project, 'lock-ready.txt'));
    [Threading.Thread]::Sleep(90000);
    [IO.File]::WriteAllText([IO.Path]::Combine($project, 'late.txt'), 'unexpected')
} finally { $lock.Dispose() };
