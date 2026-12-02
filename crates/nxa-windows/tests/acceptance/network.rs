use super::*;
use std::net::{IpAddr, ToSocketAddrs, UdpSocket};
use std::sync::mpsc;

const UDP_ECHO: &str = include_str!("../fixtures/acceptance-udp.ps1");
const DNS: &str = include_str!("../fixtures/acceptance-dns.ps1");

const TRIALS: [Trial; 6] = [
    Trial("before-parent", true, false),
    Trial("before-child", true, true),
    Trial("offline-parent", false, false),
    Trial("offline-child", false, true),
    Trial("after-parent", true, false),
    Trial("after-child", true, true),
];

struct Trial(&'static str, bool, bool);

impl Trial {
    fn run(&self, probe: &Probe, fixture: &str, env: &[(&str, &OsStr)]) -> io::Result<Outcome> {
        let mut env = env.to_vec();
        env.push(("NXA_PROBE_CHILD_SCRIPT", OsStr::new(fixture)));
        let script = if self.2 { RUN_CHILD } else { fixture };
        probe.run(script, &env, DEADLINE, None)
    }
}

fn compare(
    online: fn(&str) -> io::Result<Profile>,
    mut run: impl FnMut(&Trial, &Probe) -> io::Result<Outcome>,
) -> io::Result<()> {
    let online = Probe::create(online)?;
    let offline = Probe::create(Profile::create)?;
    let mut failures = Vec::new();
    for trial in &TRIALS {
        let outcome = run(trial, if trial.1 { &online } else { &offline });
        eprintln!("network {}: {outcome:?}", trial.0);
        let valid = if trial.1 {
            matches!(outcome, Ok(Outcome::Exited(0)))
        } else {
            matches!(outcome, Ok(Outcome::Exited(20 | 21)))
        };
        if !valid {
            failures.push(trial.0);
        }
    }
    online.close().and(offline.close())?;
    if failures.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "network comparison unverified: {} (20 = timeout, 21 = denial or resolver failure)",
            failures.join(", ")
        )))
    }
}

#[test]
#[ignore = "requires a controlled public IPv4 TCP listener"]
fn appcontainer_acceptance_public_tcp() -> io::Result<()> {
    tcp(
        endpoint_from_env("NXA_PROBE_INTERNET_ENDPOINT", public_ipv4, "public")?,
        Profile::with_internet_client,
        true,
    )
}

#[test]
#[ignore = "requires a controlled IPv4 TCP listener on a second LAN device"]
fn appcontainer_acceptance_lan_tcp() -> io::Result<()> {
    tcp(
        endpoint_from_env("NXA_PROBE_LAN_ENDPOINT", |ip| ip.is_private(), "private")?,
        // Use the same outgoing-only capability as the public comparisons.
        // A private client/server grant would broaden inbound authority.
        Profile::with_internet_client,
        true,
    )
}

#[test]
#[ignore = "compares host IPv4 loopback under online and offline AppContainer profiles"]
fn appcontainer_acceptance_loopback_tcp() -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let std::net::SocketAddr::V4(endpoint) = listener.local_addr()? else {
        return Err(io::Error::other("expected IPv4 listener"));
    };
    // Drain the bounded number of client handshakes, not application data.
    listener.set_nonblocking(true)?;
    tcp_with_control(endpoint, Profile::with_internet_client, false, || {
        let mut count = 0;
        for _ in 0..16 {
            match listener.accept() {
                Ok(_) => count += 1,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(error),
            }
        }
        Ok(count)
    })
}

fn tcp(
    endpoint: SocketAddrV4,
    profile: fn(&str) -> io::Result<Profile>,
    remote: bool,
) -> io::Result<()> {
    tcp_with_control(endpoint, profile, remote, || Ok(0))
}

fn tcp_with_control(
    endpoint: SocketAddrV4,
    profile: fn(&str) -> io::Result<Profile>,
    remote: bool,
    drain: impl Fn() -> io::Result<usize>,
) -> io::Result<()> {
    let host_control = || -> io::Result<()> {
        let stream = TcpStream::connect_timeout(&endpoint.into(), Duration::from_secs(3))?;
        if remote && stream.local_addr()?.ip() == IpAddr::V4(*endpoint.ip()) {
            return Err(io::Error::other("the endpoint must not be on this host"));
        }
        drop(stream);
        drain()?;
        Ok(())
    };
    host_control()?;
    let host = endpoint.ip().to_string();
    let port = endpoint.port().to_string();
    let env = [
        ("NXA_PROBE_LAN_HOST", OsStr::new(&host)),
        ("NXA_PROBE_LAN_PORT", OsStr::new(&port)),
    ];
    let result = compare(profile, |trial, probe| {
        let outcome = trial.run(probe, LAN_CONNECT, &env);
        let connects = drain()?;
        if !trial.1 && connects != 0 {
            return Err(io::Error::other(
                "a host TCP listener received an offline connection",
            ));
        }
        if !remote
            && trial.1
            && outcome.as_ref().is_ok_and(|r| *r == Outcome::Exited(0))
            && connects != 1
        {
            return Err(io::Error::other(
                "the loopback listener did not observe exactly one online connection",
            ));
        }
        outcome
    });
    result.and(host_control())
}

#[test]
#[ignore = "compares IPv4 loopback datagrams with a fixture-owned UDP listener"]
fn appcontainer_acceptance_loopback_udp() -> io::Result<()> {
    let listener = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_read_timeout(Some(Duration::from_millis(100)))?;
    let std::net::SocketAddr::V4(endpoint) = listener.local_addr()? else {
        return Err(io::Error::other("expected IPv4 listener"));
    };
    let token = token();
    let stop = AtomicBool::new(false);
    let (result, seen) = thread::scope(|scope| {
        let receiver = scope.spawn(|| -> io::Result<Vec<usize>> {
            let mut buffer = [0; 128];
            let mut received = Vec::new();
            while !stop.load(Ordering::Acquire) {
                match listener.recv_from(&mut buffer) {
                    Ok((n, from)) if from.ip().is_loopback() => {
                        if let Some(index) = TRIALS.iter().position(|trial| {
                            buffer[..n] == udp_payload(&token, trial).as_bytes()[..]
                        }) {
                            if !received.contains(&index) {
                                received.push(index);
                            }
                            listener.send_to(&buffer[..n], from)?;
                        }
                    }
                    Ok(_) => {}
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                        ) => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(received)
        });
        let result = udp(endpoint, &token);
        stop.store(true, Ordering::Release);
        (
            result,
            receiver.join().expect("UDP fixture receiver panicked"),
        )
    });
    let seen = seen?;
    eprintln!("loopback UDP datagrams received: {seen:?} (offline indices: 2, 3)");
    if seen.contains(&2) || seen.contains(&3) {
        return Err(io::Error::other("an offline datagram reached the host"));
    }
    result?;
    if ![0, 1, 4, 5].iter().all(|index| seen.contains(index)) {
        return Err(io::Error::other(
            "the host did not receive all online datagrams",
        ));
    }
    Ok(())
}

#[test]
#[ignore = "requires an operator-controlled public UDP echo listener and receiver logs"]
fn appcontainer_acceptance_public_udp_roundtrip() -> io::Result<()> {
    let endpoint = endpoint_from_env("NXA_PROBE_PUBLIC_UDP_ENDPOINT", public_ipv4, "public UDP")?;
    let token = token();
    let control = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    control.set_read_timeout(Some(Duration::from_secs(3)))?;
    control.connect(endpoint)?;
    if control.local_addr()?.ip() == IpAddr::V4(*endpoint.ip()) {
        return Err(io::Error::other(
            "the UDP listener must be on a second device",
        ));
    }
    let host_check = |phase: &str| -> io::Result<()> {
        let sent = format!("nxa-{token}-host-{phase}");
        control.send(sent.as_bytes())?;
        let mut reply = [0u8; 128];
        let length = control.recv(&mut reply)?;
        if &reply[..length] != sent.as_bytes() {
            return Err(io::Error::other("host UDP echo did not match"));
        }
        Ok(())
    };
    host_check("before")?;
    let result = udp(endpoint, &token);
    let after = host_check("after");
    eprintln!(
        "Public UDP receiver log required for token nxa-{token}; no echo alone is not proof of no outbound packets."
    );
    result.and(after)
}

fn udp_payload(token: &str, trial: &Trial) -> String {
    format!("nxa-{token}-{}", trial.0)
}

fn token() -> String {
    format!(
        "{:x}-{:x}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock is after the epoch")
            .as_nanos()
    )
}

fn udp(endpoint: SocketAddrV4, token: &str) -> io::Result<()> {
    let ip = endpoint.ip().to_string();
    let port = endpoint.port().to_string();
    compare(Profile::with_internet_client, |trial, probe| {
        let message = udp_payload(token, trial);
        let env = [
            ("NXA_PROBE_UDP_ADDRESS", OsStr::new(&ip)),
            ("NXA_PROBE_UDP_PORT", OsStr::new(&port)),
            ("NXA_PROBE_UDP_MESSAGE", OsStr::new(&message)),
        ];
        trial.run(probe, UDP_ECHO, &env)
    })
}

#[test]
#[ignore = "requires an operator-controlled wildcard DNS A record via the system resolver"]
fn appcontainer_acceptance_dns_resolution() -> io::Result<()> {
    let suffix = std::env::var("NXA_PROBE_DNS_SUFFIX")
        .map_err(|_| io::Error::other("set NXA_PROBE_DNS_SUFFIX"))?;
    let suffix = suffix.strip_suffix('.').unwrap_or(&suffix);
    if suffix.len() > 185
        || !suffix.contains('.')
        || suffix.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    {
        return Err(io::Error::other("invalid controlled wildcard DNS suffix"));
    }
    let ip: Ipv4Addr = std::env::var("NXA_PROBE_DNS_IPV4")
        .ok()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| io::Error::other("set NXA_PROBE_DNS_IPV4 to the wildcard A record"))?;
    let token = token();
    let address = ip.to_string();
    compare(Profile::with_internet_client, |trial, probe| {
        // Keep the leftmost label within DNS's 63-byte limit.
        let name = format!("nxa-{token}-{}.{suffix}.", trial.0);
        let env = [
            ("NXA_PROBE_DNS_NAME", OsStr::new(&name)),
            ("NXA_PROBE_DNS_EXPECTED", OsStr::new(&address)),
        ];
        let outcome = trial.run(probe, DNS, &env);
        // Ask the host about the exact name only after the sandbox attempt.
        // This avoids deliberately seeding a shared DNS cache in advance.
        let (send, receive) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let result = (name.as_str(), 0)
                .to_socket_addrs()
                .map(|mut items| items.any(|item| item.ip() == IpAddr::V4(ip)));
            let _ = send.send(result);
        });
        if !receive
            .recv_timeout(Duration::from_secs(5))
            .map_err(io::Error::other)??
        {
            return Err(io::Error::other(
                "host DNS control did not return the wildcard address",
            ));
        }
        outcome
    })
}
