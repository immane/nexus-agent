use std::fs;
use std::io::{self, Read};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use nxa_config::{SettingsProfile, load_settings, parse_tool_network};
use nxa_core::{CancellationToken, ExecutionStatus};
use nxa_tools::windows_exec::fixture_host_exec;

use super::windows_exec::{Fixture, context, scope};

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -NetworkMapping"]
fn operator_network_setting_reaches_parent_and_child() -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    let address = listener.local_addr()?;
    drop(TcpStream::connect_timeout(
        &address,
        Duration::from_secs(2),
    )?);
    drop(listener.accept()?);
    let script = workload(address.port());

    // Keep the exact workload and listener constant. A positive control
    // after the deny distinguishes policy from a dead or unreachable listener.
    for (phase, cli_value, base_network, expected) in [
        ("network-before", "enabled", false, "connected"),
        ("network-denied", "disabled", true, "blocked"),
        ("network-after", "enabled", false, "connected"),
    ] {
        let fixture = Fixture::new(phase)?;
        let base = fixture.checkout.with_file_name("base.jsonc");
        fs::write(
            &base,
            format!(
                r#"{{"revision":1,"defaults":{{"tools":{{"network_access":{base_network}}}}}}}"#
            ),
        )?;
        let mut settings = load_settings(SettingsProfile::Server, Some(&base), &[]).unwrap();
        assert_eq!(settings.tools().network_access, base_network);
        settings.override_tool_network(Some(parse_tool_network(cli_value).unwrap()));

        let call = fixture.call(&script);
        let port =
            fixture_host_exec(fixture.paths()?, settings.tools(), call.clone(), scope()).unwrap();
        // Once registered, the tool must use its original settings snapshot.
        settings.override_tool_network(Some(base_network));
        let result = port.port().execute(
            &call,
            &context(
                CancellationToken::new(),
                Instant::now() + Duration::from_secs(25),
            ),
        );
        fixture.assert_no_requests()?;
        let received = read_markers(&listener)?;
        let expected_markers: &[u8] = if cli_value == "enabled" { b"CP" } else { b"" };
        assert_eq!(
            result.status(),
            ExecutionStatus::Succeeded,
            "{phase}: {result:?}; listener markers: {received:?}"
        );
        let output: Vec<_> = result.content().lines().collect();
        assert_eq!(
            output,
            [format!("parent:{expected}"), format!("child:{expected}")],
            "{phase}: listener markers: {received:?}"
        );
        assert_eq!(received, expected_markers, "{phase}: {result:?}");
        eprintln!("Windows MXC network mapping: {phase} {expected} for parent and child");
    }
    Ok(())
}

fn read_markers(listener: &TcpListener) -> io::Result<Vec<u8>> {
    let mut markers = Vec::with_capacity(2);
    // The workload is finished; no further accepts or reads can wait
    // indefinitely, including when a negative control leaks a connection.
    loop {
        match listener.accept() {
            Ok((mut stream, peer)) => {
                assert!(peer.ip().is_loopback());
                assert!(markers.len() < 2, "unexpected third connection");
                stream.set_nonblocking(false)?;
                stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                let mut received = [0];
                stream.read_exact(&mut received)?;
                markers.push(received[0]);
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                markers.sort_unstable();
                return Ok(markers);
            }
            Err(error) => return Err(error),
        }
    }
}

fn workload(port: u16) -> String {
    fn connect(port: u16, marker: u8) -> String {
        format!(
            "$ErrorActionPreference='Stop';$connected=$false;\
             $address=[Net.IPAddress]::Loopback;\
             $client=[Net.Sockets.TcpClient]::new($address.AddressFamily);\
             try {{\
               $pending=$client.BeginConnect($address,{port},$null,$null);\
               if ($pending.AsyncWaitHandle.WaitOne(3000)) {{\
                 $client.EndConnect($pending);$connected=$true;\
                 $client.GetStream().WriteByte({marker})\
               }}\
             }} catch {{\
               $cause=$_.Exception.GetBaseException();\
               if ($connected -or $cause -isnot [Net.Sockets.SocketException] -or \
                   $cause.SocketErrorCode -notin @('AccessDenied','TimedOut','NetworkUnreachable','HostUnreachable')) \
               {{throw}}\
             }} finally {{$client.Dispose()}};"
        )
    }
    let parent = connect(port, b'P');
    // Use the same explicit executable and UTF-16LE encoded argument as
    // the native matrix. Distinct child exit codes prove it executed the
    // connection check without relying on inherited stdout.
    let child = format!(
        "{}if ($connected) {{exit 10}} else {{exit 11}}",
        connect(port, b'C')
    )
    .replace('\'', "''");
    format!(
        "{parent}if ($connected) {{'parent:connected'}} else {{'parent:blocked'}};\
         $start=[Diagnostics.ProcessStartInfo]::new();\
         $start.FileName=Join-Path $PSHOME 'powershell.exe';\
         $start.WorkingDirectory=[IO.Directory]::GetCurrentDirectory();\
         $start.UseShellExecute=$false;\
         $encoded=[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes('{child}'));\
         $start.Arguments='-NoLogo -NoProfile -NonInteractive -EncodedCommand '+$encoded;\
         try {{$child=[Diagnostics.Process]::Start($start)}} catch {{'child:start-failed';exit 21}};\
         try {{$child.WaitForExit();$childCode=$child.ExitCode}} finally {{$child.Dispose()}};\
         switch ($childCode) {{\
           10 {{'child:connected';exit 0}} \
           11 {{'child:blocked';exit 0}} \
           default {{'child:unexpected-exit='+$childCode;exit 22}}\
         }}"
    )
}
