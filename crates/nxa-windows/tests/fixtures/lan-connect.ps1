$ErrorActionPreference = 'Stop';
$client = New-Object Net.Sockets.TcpClient;
try {
    $pending = $client.BeginConnect([Net.IPAddress]::Parse($env:NXA_PROBE_LAN_HOST), [int]$env:NXA_PROBE_LAN_PORT, $null, $null);
    if (-not $pending.AsyncWaitHandle.WaitOne(5000)) { exit 20 };
    $client.EndConnect($pending);
    exit 0
} catch {
    $cause = $_.Exception.GetBaseException();
    if ($cause -is [Net.Sockets.SocketException] -and
        $cause.SocketErrorCode -eq [Net.Sockets.SocketError]::AccessDenied) { exit 21 };
    if ($cause -is [Net.Sockets.SocketException]) { exit (65536 + $cause.NativeErrorCode) };
    exit 22
} finally { $client.Dispose() };
