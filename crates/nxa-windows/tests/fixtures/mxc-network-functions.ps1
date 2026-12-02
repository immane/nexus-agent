# Fixed TCP and system-resolver checks, shared between host and sandbox.
function Test-MxcTcp {
    param([Net.IPAddress]$Address, [int]$Port)

    $client = [Net.Sockets.TcpClient]::new($Address.AddressFamily)
    try {
        $pending = $client.BeginConnect($Address, $Port, $null, $null)
        if (-not $pending.AsyncWaitHandle.WaitOne(3000)) { return $false }
        $client.EndConnect($pending)
        return $true
    } catch {
        $cause = $_.Exception.GetBaseException()
        if ($cause -is [Net.Sockets.SocketException] -and
            $cause.SocketErrorCode -in @('AccessDenied', 'TimedOut', 'NetworkUnreachable', 'HostUnreachable')) {
            return $false
        }
        throw
    } finally {
        $client.Dispose()
    }
}

function Get-MxcDnsAddresses {
    param([string]$Name)

    try {
        $pending = [Net.Dns]::BeginGetHostAddresses($Name, $null, $null)
        if ($pending.AsyncWaitHandle.WaitOne(4000)) {
            [Net.Dns]::EndGetHostAddresses($pending)
        }
    } catch {
        $cause = $_.Exception.GetBaseException()
        if ($cause -isnot [Net.Sockets.SocketException] -or
            $cause.SocketErrorCode -notin @('AccessDenied', 'TimedOut', 'HostNotFound', 'NoData', 'TryAgain', 'NoRecovery', 'NetworkUnreachable', 'HostUnreachable')) {
            throw
        }
    }
}
