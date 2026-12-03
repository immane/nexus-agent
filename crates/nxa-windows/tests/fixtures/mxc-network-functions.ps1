# Fixed TCP, UDP echo, and system-resolver checks, shared between host and sandbox.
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

function Test-MxcUdpEcho {
    param([Net.IPEndPoint]$Endpoint, [string]$Token)

    $client = [Net.Sockets.UdpClient]::new($Endpoint.AddressFamily)
    try {
        $client.Client.ReceiveTimeout = 3000
        $client.Connect($Endpoint)
        $data = [Text.Encoding]::ASCII.GetBytes($Token)
        [void]$client.Send($data, $data.Length)
        $sender = [Net.IPEndPoint]::new([Net.IPAddress]::Any, 0)
        $reply = $client.Receive([ref]$sender)
        if ([Text.Encoding]::ASCII.GetString($reply) -cne $Token) {
            throw 'UDP echo reply did not match the synthetic token.'
        }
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
