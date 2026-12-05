$ErrorActionPreference = 'Stop';
$client = New-Object Net.Sockets.UdpClient;
try {
    $client.Connect([Net.IPAddress]::Parse($env:NXA_PROBE_UDP_ADDRESS), [int]$env:NXA_PROBE_UDP_PORT);
    $client.Client.ReceiveTimeout = 3000;
    $payload = [Text.Encoding]::ASCII.GetBytes($env:NXA_PROBE_UDP_MESSAGE);
    [void]$client.Send($payload, $payload.Length);
    $sender = [Net.IPEndPoint]::new([Net.IPAddress]::Any, 0);
    $reply = $client.Receive([ref]$sender);
    if ([Text.Encoding]::ASCII.GetString($reply) -cne $env:NXA_PROBE_UDP_MESSAGE) { exit 22 };
    exit 0
} catch {
    $cause = $_.Exception.GetBaseException();
    if ($cause -is [Net.Sockets.SocketException]) {
        if ($cause.SocketErrorCode -eq 'TimedOut') { exit 20 };
        if ($cause.SocketErrorCode -eq 'AccessDenied') { exit 21 };
        exit (65536 + $cause.NativeErrorCode)
    };
    exit 22
} finally { $client.Dispose() };
