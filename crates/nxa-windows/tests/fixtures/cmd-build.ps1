$ErrorActionPreference = 'Stop';
try {
    $start = New-Object Diagnostics.ProcessStartInfo;
    $start.FileName = $env:ComSpec;
    $start.WorkingDirectory = $env:NXA_PROBE_PROJECT;
    $start.Arguments = '/d /c copy /b input.txt cmd-output.txt';
    $start.UseShellExecute = $false;
    $child = [Diagnostics.Process]::Start($start);
} catch {
    $cause = $_.Exception.GetBaseException();
    if ($cause -is [ComponentModel.Win32Exception] -and
        $cause.NativeErrorCode -gt 0 -and $cause.NativeErrorCode -le 65535) {
        exit (65536 + $cause.NativeErrorCode)
    }
    exit 65536
};
try {
    $child.WaitForExit();
    exit $child.ExitCode
} finally { $child.Dispose() };
