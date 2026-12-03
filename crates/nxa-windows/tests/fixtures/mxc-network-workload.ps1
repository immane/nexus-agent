# Appended to mxc-network-functions.ps1 by the host.
$ErrorActionPreference = 'Stop'
$phase = $env:NXA_MXC_PHASE
$mode = $env:NXA_MXC_MODE
if ($phase -notin @('parent', 'child') -or $mode -notin @('online', 'offline')) {
    throw 'Unexpected network workload phase or mode.'
}
$failure = switch ($env:NXA_MXC_NETWORK_CASE) {
    'Tcp' {
        $address = [Net.IPAddress]::Parse($env:NXA_MXC_ADDRESS)
        $observed = Test-MxcTcp $address ([int]$env:NXA_MXC_PORT)
        if ($observed -ne ($mode -eq 'online')) {
            "unexpected TCP result (connected=$observed)"
        }
    }
    'Udp' {
        $address = [Net.IPAddress]::Parse($env:NXA_MXC_ADDRESS)
        $port = [int]$env:NXA_MXC_PORT
        $client = [Net.Sockets.UdpClient]::new($address.AddressFamily)
        try {
            $data = [Text.Encoding]::ASCII.GetBytes("$($env:NXA_MXC_TOKEN)|$phase")
            [void]$client.Send($data, $data.Length, [Net.IPEndPoint]::new($address, $port))
        } catch {
            # Send can also succeed while WFP drops the packet. The host must check delivery.
            $cause = $_.Exception.GetBaseException()
            if ($mode -ne 'offline' -or $cause -isnot [Net.Sockets.SocketException] -or
                $cause.SocketErrorCode -notin @('AccessDenied', 'NetworkUnreachable', 'HostUnreachable')) {
                throw
            }
        } finally {
            $client.Dispose()
        }
    }
    'UdpEcho' {
        $address = [Net.IPAddress]::Parse($env:NXA_MXC_ADDRESS)
        $endpoint = [Net.IPEndPoint]::new($address, [int]$env:NXA_MXC_PORT)
        $echo = Test-MxcUdpEcho $endpoint "$($env:NXA_MXC_TOKEN)-$phase"
        if ($echo -ne ($mode -eq 'online')) {
            "unexpected UDP echo result (echo=$echo)"
        }
    }
    'Dns' {
        $name = if ($phase -eq 'parent') { $env:NXA_MXC_DNS_PARENT } else { $env:NXA_MXC_DNS_CHILD }
        $addresses = @(Get-MxcDnsAddresses $name)
        if ($mode -eq 'online') {
            if ($addresses.IPAddressToString -notcontains $env:NXA_MXC_ADDRESS) {
                'DNS did not return the controlled wildcard address.'
            }
        } elseif ($addresses.Count -ne 0) {
            'the offline workload resolved a fresh DNS name.'
        }
    }
    default { throw 'Unknown fixed network case.' }
}
if ($failure) {
    Write-Output "${phase}: $($env:NXA_MXC_NETWORK_CASE) $mode check failed: $failure"
} else {
    Write-Output "${phase}: $($env:NXA_MXC_NETWORK_CASE) $mode check completed."
}

# An unexpected observation in the parent should not hide the child's.
if ($phase -eq 'parent') {
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $env:NXA_MXC_POWERSHELL
    $start.Arguments = '-NoLogo -NoProfile -NonInteractive -EncodedCommand ' + $env:NXA_MXC_WORKLOAD
    $start.WorkingDirectory = $env:NXA_MXC_CHECKOUT
    $start.UseShellExecute = $false
    $start.EnvironmentVariables['NXA_MXC_PHASE'] = 'child'
    $child = [Diagnostics.Process]::Start($start)
    try {
        $child.WaitForExit()
        if ($child.ExitCode -ne 0) { throw "Network child failed (exit $($child.ExitCode))." }
    } finally {
        $child.Dispose()
    }
}
if ($failure) { exit 1 }
