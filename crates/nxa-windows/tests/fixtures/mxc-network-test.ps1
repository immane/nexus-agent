# Host side of the fixed MXC network experiments.
. (Join-Path $PSScriptRoot 'mxc-network-functions.ps1')

function ConvertTo-MxcIPv4Endpoint {
    param([string]$Endpoint, [switch]$Private)

    if ($Endpoint -notmatch '^([0-9]{1,3}(?:\.[0-9]{1,3}){3}):([0-9]{1,5})$') {
        throw 'Use a numeric IPv4:port endpoint you control.'
    }
    $address = [Net.IPAddress]::Parse($Matches[1])
    $port = [int]$Matches[2]
    if ($address.IPAddressToString -cne $Matches[1] -or $port -lt 1 -or $port -gt 65535) {
        throw 'Invalid IPv4 endpoint.'
    }
    $a, $b, $c = $address.GetAddressBytes()[0..2]
    $isPrivate = $a -eq 10 -or ($a -eq 172 -and $b -ge 16 -and $b -le 31) -or ($a -eq 192 -and $b -eq 168)
    $reserved = $a -in @(0, 127) -or $a -ge 224 -or
        ($a -eq 100 -and $b -ge 64 -and $b -le 127) -or ($a -eq 169 -and $b -eq 254) -or
        ($a -eq 192 -and (($b -eq 0 -and $c -in @(0, 2)) -or ($b -eq 88 -and $c -eq 99))) -or
        ($a -eq 198 -and ($b -in @(18, 19) -or ($b -eq 51 -and $c -eq 100))) -or
        ($a -eq 203 -and $b -eq 0 -and $c -eq 113)
    if ($isPrivate -ne [bool]$Private -or $reserved) {
        throw 'Endpoint address is outside the required public or RFC 1918 scope.'
    }
    [Net.IPEndPoint]::new($address, $port)
}

function Assert-MxcUdpReceipt {
    param([Net.Sockets.UdpClient]$Listener, [string]$Token, [bool]$Expected)

    $sender = [Net.IPEndPoint]::new([Net.IPAddress]::Any, 0)
    $seen = @()
    for ($index = 0; $index -lt 2; $index++) {
        try {
            $bytes = $Listener.Receive([ref]$sender)
        } catch {
            $cause = $_.Exception.GetBaseException()
            if ($cause -isnot [Net.Sockets.SocketException] -or $cause.SocketErrorCode -ne 'TimedOut') {
                throw
            }
            if (-not $Expected) { return }
            throw 'Host did not receive both expected UDP datagrams.'
        }
        $message = [Text.Encoding]::ASCII.GetString($bytes)
        if ($message -notin @("$Token|parent", "$Token|child") -or
            -not [Net.IPAddress]::IsLoopback($sender.Address)) {
            throw 'Unexpected datagram reached the disposable UDP listener.'
        }
        if (-not $Expected) {
            throw 'An offline workload datagram reached the host listener.'
        }
        $seen += $message
    }
    if ("$Token|parent" -notin $seen -or "$Token|child" -notin $seen) {
        throw 'Missing parent or child UDP datagram.'
    }
}

function Invoke-MxcNetworkCase {
    param($TestHost, [string]$Root, [string]$Case, [bool]$Run,
        [string]$PublicEndpoint, [string]$LanEndpoint, [string]$DnsSuffix, [string]$DnsIPv4)

    $protocol = 'Tcp'
    $loopback = $Case -in @('LoopbackTcp4', 'LoopbackTcp6', 'LoopbackUdp4')
    $endpoint = switch ($Case) {
        'LoopbackTcp4' { [Net.IPEndPoint]::new([Net.IPAddress]::Loopback, 9) }
        'LoopbackTcp6' { [Net.IPEndPoint]::new([Net.IPAddress]::IPv6Loopback, 9) }
        'LoopbackUdp4' {
            $protocol = 'Udp'
            [Net.IPEndPoint]::new([Net.IPAddress]::Loopback, 9)
        }
        'PublicTcp' { ConvertTo-MxcIPv4Endpoint $PublicEndpoint }
        'LanTcp' { ConvertTo-MxcIPv4Endpoint $LanEndpoint -Private }
        'Dns' {
            $protocol = 'Dns'
            $suffix = $DnsSuffix.TrimEnd('.')
            $labels = $suffix.Split('.')
            if ($suffix.Length -gt 210 -or $labels.Count -lt 2 -or
                ($labels | Where-Object { $_ -notmatch '^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$' })) {
                throw 'Supply an operator-controlled wildcard DNS suffix.'
            }
            $address = [Net.IPAddress]::Parse($DnsIPv4)
            if ($address.AddressFamily -ne 'InterNetwork' -or $address.IPAddressToString -cne $DnsIPv4) {
                throw 'Supply the wildcard DNS record''s numeric IPv4 address.'
            }
            [Net.IPEndPoint]::new($address, 0)
        }
        default { throw 'Unknown fixed network experiment.' }
    }
    $workload = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'mxc-network-functions.ps1')) + "`n" +
        [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'mxc-network-workload.ps1'))
    $tcp = $null
    $udp = $null
    try {
        if ($Run -and $loopback -and $protocol -eq 'Tcp') {
            $tcp = [Net.Sockets.TcpListener]::new($endpoint.Address, 0)
            $tcp.Start(16)
            $endpoint = $tcp.LocalEndpoint
        } elseif ($Run -and $loopback) {
            $udp = [Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new($endpoint.Address, 0))
            $udp.Client.ReceiveTimeout = 750
            $endpoint = $udp.Client.LocalEndPoint
        }
        if ($Run -and $protocol -eq 'Tcp' -and -not (Test-MxcTcp $endpoint.Address $endpoint.Port)) {
            throw 'The unrestricted host TCP control could not connect.'
        }

        # Bracket the denial check with positive parent and child controls.
        foreach ($mode in @('online', 'offline', 'online')) {
            $phaseRoot = Join-Path $Root ([Guid]::NewGuid().ToString('N'))
            [void][IO.Directory]::CreateDirectory($phaseRoot)
            $token = [Guid]::NewGuid().ToString('N')
            $extra = @(
                "NXA_MXC_NETWORK_CASE=$protocol"
                "NXA_MXC_MODE=$mode"
                "NXA_MXC_ADDRESS=$($endpoint.Address)"
                "NXA_MXC_PORT=$($endpoint.Port)"
                "NXA_MXC_TOKEN=$token"
            )
            if ($protocol -eq 'Dns') {
                $parent = "nxa-$token-p.$suffix."
                $child = "nxa-$token-c.$suffix."
                $extra += @("NXA_MXC_DNS_PARENT=$parent", "NXA_MXC_DNS_CHILD=$child")
            }
            $policy = New-MxcTestPolicy $TestHost $phaseRoot $workload $extra
            if ($mode -eq 'online') {
                $policy.network.egress.default = 'allow'
                if ($loopback) { $policy.network.ingress.hostLoopback = 'allow' }
            }
            $config = Join-Path $Root 'policy.json'
            Write-MxcTestPolicy $config $policy
            Write-Host "$Case / $mode"
            Assert-MxcTestRequest $TestHost $config
            if ($Run) {
                $reply = Invoke-MxcTestExecutor $TestHost $config
                Show-MxcTestOutput $reply
                if ($reply.ExitCode -ne 0) {
                    throw "MXC network $mode workload failed (exit $($reply.ExitCode))."
                }
                if (-not $reply.Stdout.Contains("parent: $protocol $mode check completed.") -or
                    -not $reply.Stdout.Contains("child: $protocol $mode check completed.")) {
                    throw 'Both network workload completion markers are required.'
                }
                if ($udp) { Assert-MxcUdpReceipt $udp $token ($mode -eq 'online') }
                if ($protocol -eq 'Dns') {
                    # Resolve these exact names from the host only afterwards, to
                    # avoid seeding a shared resolver cache before the deny check.
                    foreach ($name in @($parent, $child)) {
                        $addresses = @(Get-MxcDnsAddresses $name)
                        if ($addresses.IPAddressToString -notcontains $DnsIPv4) {
                            throw 'Host DNS control did not resolve the fresh name to its expected address.'
                        }
                    }
                }
            }
            if (-not $Run -and $mode -eq 'offline') { break }
        }
        if ($Run -and $protocol -eq 'Tcp' -and -not (Test-MxcTcp $endpoint.Address $endpoint.Port)) {
            throw 'The unrestricted host TCP recheck could not connect.'
        }
    } finally {
        if ($udp) { $udp.Dispose() }
        if ($tcp) { $tcp.Stop() }
    }
}
