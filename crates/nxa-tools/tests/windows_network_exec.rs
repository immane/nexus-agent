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
        assert_eq!(
            result.status(),
            ExecutionStatus::Succeeded,
            "{phase}: {result:?}"
        );
        let output: Vec<_> = result.content().lines().collect();
        assert_eq!(
            output,
            [format!("parent:{expected}"), format!("child:{expected}")]
        );
        if cli_value == "enabled" {
            for expected in [b'P', b'C'] {
                let (mut stream, peer) = listener.accept()?;
                assert!(peer.ip().is_loopback());
                stream.set_nonblocking(false)?;
                stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                let mut received = [0];
                stream.read_exact(&mut received)?;
                assert_eq!(received, [expected]);
            }
        }
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock,
            "{phase}: unexpected connection"
        );
        fixture.assert_no_requests()?;
        eprintln!("Windows MXC network mapping: {phase} {expected} for parent and child");
    }
    Ok(())
}

fn workload(port: u16) -> String {
    fn connect(port: u16, role: &str, marker: u8) -> String {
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
             }} finally {{$client.Dispose()}};\
             if ($connected) {{'{role}:connected'}} else {{'{role}:blocked'}};"
        )
    }
    let parent = connect(port, "parent", b'P');
    let child = connect(port, "child", b'C').replace('\'', "''");
    format!(
        "{parent}& (Join-Path $PSHOME 'powershell.exe') -NoLogo -NoProfile -NonInteractive -Command '{child}';\
         exit $LASTEXITCODE"
    )
}
