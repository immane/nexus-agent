$ErrorActionPreference = 'Stop';
try {
    $pending = [Net.Dns]::BeginGetHostAddresses($env:NXA_PROBE_DNS_NAME, $null, $null);
    if (-not $pending.AsyncWaitHandle.WaitOne(4000)) { exit 20 };
    $addresses = [Net.Dns]::EndGetHostAddresses($pending);
    if ($addresses.IPAddressToString -notcontains $env:NXA_PROBE_DNS_EXPECTED) { exit 22 };
    exit 0
} catch {
    $cause = $_.Exception.GetBaseException();
    if ($cause -is [Net.Sockets.SocketException]) {
        if ($cause.SocketErrorCode -in @('AccessDenied', 'HostNotFound', 'NoData', 'TryAgain', 'TimedOut')) { exit 21 };
        exit (65536 + $cause.NativeErrorCode)
    };
    exit 22
};
