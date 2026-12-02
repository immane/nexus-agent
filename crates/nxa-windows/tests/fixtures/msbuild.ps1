$ErrorActionPreference = 'Stop';
$start = New-Object Diagnostics.ProcessStartInfo;
$start.FileName = $env:NXA_PROBE_MSBUILD;
$start.WorkingDirectory = $env:NXA_PROBE_PROJECT;
$start.Arguments = '/nologo /m:1 /nodeReuse:false /target:Build Probe.proj';
$start.UseShellExecute = $false;
try {
    $child = [Diagnostics.Process]::Start($start);
    try {
        $child.WaitForExit();
        $code = $child.ExitCode;
    } finally { $child.Dispose() };
    if ($code -ne 0) { exit $code }
} catch { exit 30 };
try {
    $assemblyPath = [IO.Path]::Combine($env:NXA_PROBE_PROJECT, 'Probe.dll');
    $assembly = [Reflection.Assembly]::ReflectionOnlyLoadFrom($assemblyPath);
    $fixture = $assembly.GetType('Nxa.Probe.Fixture', $true);
    if ($null -eq $fixture.GetMethod('Marker')) { exit 31 }
} catch { exit 31 };
exit 0;
