//! Native Windows HTTPS. Schannel verifies the peer against Windows trust
//! and the configured hostname before any provider request is sent.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use native_tls::{HandshakeError, Protocol, TlsConnector, TlsStream};
use nxa_core::{ErrorCategory, ProviderContext, ProviderEvent};

use super::{ChunkSource, check_live, connect_plain, provider_error, retryable_provider_error};

const TLS_POLL: Duration = Duration::from_millis(20);

pub(super) fn spawn_tls(
    host: &str,
    port: u16,
    head: &[u8],
    body: &[u8],
    context: &ProviderContext,
    deadline: Option<Instant>,
    connect_timeout: Duration,
) -> Result<NativeTlsSource, ProviderEvent> {
    check_live(context, deadline)?;
    let connector = TlsConnector::builder()
        .min_protocol_version(Some(Protocol::Tlsv12))
        .build()
        .map_err(|_| provider_error(ErrorCategory::Protocol, "native TLS is unavailable"))?;
    let connect_by = Instant::now() + connect_timeout;
    let connect_by = Some(deadline.map_or(connect_by, |end| end.min(connect_by)));
    let socket = connect_plain(host, port, context, connect_by, connect_timeout)?;
    socket.set_nonblocking(true).map_err(|_| {
        provider_error(
            ErrorCategory::Protocol,
            "provider socket configuration failed",
        )
    })?;
    check_live(context, connect_by)?;
    let mut handshake = connector.connect(host, socket);
    let mut stream = loop {
        check_live(context, connect_by)?;
        match handshake {
            Ok(stream) => break stream,
            Err(HandshakeError::WouldBlock(pending)) => {
                wait(connect_by);
                check_live(context, connect_by)?;
                handshake = pending.handshake();
            }
            Err(HandshakeError::Failure(_)) => {
                return Err(provider_error(
                    ErrorCategory::Protocol,
                    "provider TLS handshake or certificate verification failed",
                ));
            }
        }
    };
    send_verified(&mut stream, head, body, context, deadline)?;
    Ok(NativeTlsSource { stream })
}

fn send_verified(
    stream: &mut impl Write,
    head: &[u8],
    body: &[u8],
    context: &ProviderContext,
    deadline: Option<Instant>,
) -> Result<(), ProviderEvent> {
    let failed = || retryable_provider_error(ErrorCategory::Protocol, "provider request failed");
    for mut part in [head, body] {
        while !part.is_empty() {
            check_live(context, deadline)?;
            match stream.write(part) {
                Ok(0) => return Err(failed()),
                Ok(written) => part = &part[written..],
                Err(error) if error.kind() == ErrorKind::WouldBlock => wait(deadline),
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return Err(failed()),
            }
        }
    }
    loop {
        check_live(context, deadline)?;
        match stream.flush() {
            Ok(()) => return check_live(context, deadline),
            Err(error) if error.kind() == ErrorKind::WouldBlock => wait(deadline),
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Err(failed()),
        }
    }
}

fn wait(deadline: Option<Instant>) {
    std::thread::sleep(
        deadline
            .map(|end| end.saturating_duration_since(Instant::now()))
            .unwrap_or(TLS_POLL)
            .min(TLS_POLL),
    );
}

pub(super) struct NativeTlsSource {
    stream: TlsStream<TcpStream>,
}

impl ChunkSource for NativeTlsSource {
    fn next_chunk(
        &mut self,
        quantum: Duration,
        deadline: Option<Instant>,
        context: &ProviderContext,
    ) -> Result<Option<Vec<u8>>, ProviderEvent> {
        check_live(context, deadline)?;
        let mut bytes = [0; 8192];
        match self.stream.read(&mut bytes) {
            Ok(0) => Ok(None),
            Ok(read) => Ok(Some(bytes[..read].to_vec())),
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                let poll = Instant::now() + quantum.min(TLS_POLL);
                wait(Some(deadline.map_or(poll, |end| poll.min(end))));
                check_live(context, deadline)?;
                Ok(Some(Vec::new()))
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => Ok(Some(Vec::new())),
            Err(_) => Err(retryable_provider_error(
                ErrorCategory::Protocol,
                "provider response failed",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn partial_writes_keep_the_request_bytes_exact() {
        struct Partial(Vec<u8>);
        impl Write for Partial {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                let count = bytes.len().min(2);
                self.0.extend_from_slice(&bytes[..count]);
                Ok(count)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let context = ProviderContext::new(Duration::ZERO, false, None);
        let mut stream = Partial(Vec::new());
        send_verified(&mut stream, b"head", b"body", &context, None).unwrap();
        assert_eq!(stream.0, b"headbody");
    }

    #[test]
    fn stalled_peer_does_not_receive_credentials_or_hold_the_handshake_open() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let peer = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut bytes = Vec::new();
            if let Err(error) = socket.read_to_end(&mut bytes) {
                assert!(matches!(
                    error.kind(),
                    ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::ConnectionReset
                ));
            }
            bytes
        });
        let marker = b"Authorization: Bearer synthetic-private-fixture";
        let context = ProviderContext::new(Duration::ZERO, false, None);
        let result = spawn_tls(
            "127.0.0.1",
            port,
            marker,
            b"",
            &context,
            Some(Instant::now() + Duration::from_secs(3)),
            Duration::from_millis(250),
        );
        let Err(ProviderEvent::Failed(error)) = result else {
            panic!("a stalled TLS handshake must fail");
        };
        assert_eq!(error.category(), ErrorCategory::Timeout);
        assert!(
            !peer
                .join()
                .unwrap()
                .windows(marker.len())
                .any(|window| window == marker)
        );
    }
}
