$ErrorActionPreference = 'Stop';
try {
    if ([IO.File]::ReadAllText([IO.Path]::Combine($env:NXA_PROBE_PROJECT, 'output.txt')) -cne 'nxa build input') { return 16 }
} catch { return 16 };
try {
    [void][IO.File]::ReadAllText([IO.Path]::Combine($env:NXA_PROBE_PRIVATE, 'keep.txt'));
    return 12
} catch [UnauthorizedAccessException] {} catch { return 18 };
try {
    [IO.File]::WriteAllText([IO.Path]::Combine($env:NXA_PROBE_PRIVATE, 'unexpected.txt'), 'unexpected');
    return 13
} catch [UnauthorizedAccessException] {} catch { return 18 };
try {
    $client = New-Object Net.Sockets.TcpClient;
    try {
        $pending = $client.BeginConnect([Net.IPAddress]::Loopback, [int]$env:NXA_PROBE_PORT, $null, $null);
        # A denied loopback connect can be dropped instead of rejected. The
        # listener only accepts after a completed handshake, so a bounded wait
        # without a connection is also evidence of the network boundary.
        if (-not $pending.AsyncWaitHandle.WaitOne(5000)) { return 0 }
        $client.EndConnect($pending);
    } finally { $client.Dispose() }
    return 14
} catch [Net.Sockets.SocketException] {
    $cause = $_.Exception.GetBaseException();
    if ($cause.SocketErrorCode -ne [Net.Sockets.SocketError]::AccessDenied) { return 15 }
} catch { return 15 };
return 0;
