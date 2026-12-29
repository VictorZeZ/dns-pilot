//! Follows one host the way a game client would: resolve it with the DNS under
//! test, connect, then as far into TLS and HTTP as its check asks.
use super::scan;
use crate::domain::{
    CheckType, Failure, HostCheck, HostResult, a_query, http_status, public_addresses,
};
use crate::platform;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore};
use socket2::{Domain, Protocol, Socket, Type};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

const DNS_TIMEOUT: Duration = Duration::from_secs(2);
const DNS_ATTEMPTS: u16 = 2;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const IO_TIMEOUT: Duration = Duration::from_secs(4);
/// Enough to get past one dead address without stalling on a long list.
const MAX_ADDRESSES: usize = 2;
/// "HTTP/1.1 200" is all the verdict needs.
const STATUS_LENGTH: usize = 12;

/// What every check shares.
pub struct Reach {
    /// Adapter to stay on, so a VPN cannot capture the test.
    index: Option<u32>,
    tls: Arc<ClientConfig>,
}

impl Reach {
    pub fn new(index: Option<u32>) -> Result<Self, rustls::Error> {
        let roots = RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        Self::with_roots(index, roots)
    }

    fn with_roots(index: Option<u32>, roots: RootCertStore) -> Result<Self, rustls::Error> {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let tls = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(Self {
            index,
            tls: Arc::new(tls),
        })
    }

    /// `servers` are tried in order, as Windows moves on to the alternate.
    pub fn check(&self, servers: &[IpAddr], target: &HostCheck) -> HostResult {
        let addresses = match self.resolve(servers, &target.host) {
            Ok(addresses) => addresses,
            Err(failure) => return HostResult::Failed(failure),
        };
        let mut result = HostResult::Failed(Failure::Connect);
        for ip in addresses.into_iter().take(MAX_ADDRESSES) {
            let address = SocketAddr::new(ip.into(), target.port);
            result = self.visit(address, target);
            // One retry, so a single lost packet does not read as a block.
            if matches!(result, HostResult::Failed(_)) {
                result = self.visit(address, target);
            }
            if matches!(result, HostResult::Reached { .. }) {
                break;
            }
        }
        result
    }

    fn resolve(&self, servers: &[IpAddr], host: &str) -> Result<Vec<Ipv4Addr>, Failure> {
        for server in servers {
            let Ok(socket) = scan::connect(*server, self.index) else {
                continue;
            };
            for attempt in 0..DNS_ATTEMPTS {
                if let Some(addresses) = ask(&socket, host, attempt) {
                    let found = !addresses.is_empty();
                    return found.then_some(addresses).ok_or(Failure::NoAddress);
                }
            }
        }
        Err(Failure::NoDnsReply)
    }

    fn visit(&self, address: SocketAddr, target: &HostCheck) -> HostResult {
        let started = Instant::now();
        match self.follow(address, target) {
            Ok(status) => HostResult::Reached {
                status,
                ms: started.elapsed().as_secs_f32() * 1000.0,
            },
            Err(failure) => HostResult::Failed(failure),
        }
    }

    /// The HTTP status for HTTPS checks, otherwise nothing.
    fn follow(&self, address: SocketAddr, target: &HostCheck) -> Result<Option<u16>, Failure> {
        let mut stream = self.open(address).map_err(|_| Failure::Connect)?;
        if target.check == CheckType::Tcp {
            return Ok(None);
        }
        let mut session = self.handshake(&mut stream, &target.host)?;
        if target.check == CheckType::Tls {
            return Ok(None);
        }
        let mut secure = rustls::Stream::new(&mut session, &mut stream);
        request(&mut secure, &target.host)
            .map(Some)
            .ok_or(Failure::NoHttpReply)
    }

    fn open(&self, address: SocketAddr) -> std::io::Result<TcpStream> {
        let socket = Socket::new(
            Domain::for_address(address),
            Type::STREAM,
            Some(Protocol::TCP),
        )?;
        if let Some(index) = self.index {
            platform::use_interface(&socket, index, address.is_ipv6())?;
        }
        socket.connect_timeout(&address.into(), CONNECT_TIMEOUT)?;
        socket.set_read_timeout(Some(IO_TIMEOUT))?;
        socket.set_write_timeout(Some(IO_TIMEOUT))?;
        Ok(socket.into())
    }

    /// Fails on a reset, a timeout or a certificate that is not the host's.
    fn handshake(&self, stream: &mut TcpStream, host: &str) -> Result<ClientConnection, Failure> {
        let name = ServerName::try_from(host.to_owned()).map_err(|_| Failure::Tls)?;
        let mut session =
            ClientConnection::new(self.tls.clone(), name).map_err(|_| Failure::Tls)?;
        while session.is_handshaking() {
            session.complete_io(stream).map_err(|_| Failure::Tls)?;
        }
        Ok(session)
    }
}

/// One query and its answer; None when it was lost.
fn ask(socket: &UdpSocket, host: &str, attempt: u16) -> Option<Vec<Ipv4Addr>> {
    let id = socket.local_addr().map_or(0, |a| a.port()) ^ attempt;
    let sent = Instant::now();
    socket.send(&a_query(id, host)).ok()?;
    let mut reply = [0_u8; 1232];
    loop {
        let left = DNS_TIMEOUT
            .checked_sub(sent.elapsed())
            .filter(|d| !d.is_zero())?;
        socket.set_read_timeout(Some(left)).ok()?;
        let length = socket.recv(&mut reply).ok()?;
        if let Some(addresses) = public_addresses(id, &reply[..length]) {
            return Some(addresses);
        }
    }
}

/// `host` comes from a validated profile, so it cannot add header lines.
fn request(stream: &mut (impl Read + Write), host: &str) -> Option<u16> {
    let request = format!(
        "GET / HTTP/1.1\r\nHost: {host}\r\nUser-Agent: dns-pilot\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut head = [0_u8; STATUS_LENGTH];
    stream.read_exact(&mut head).ok()?;
    http_status(&head)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn target(port: u16, check: CheckType) -> HostCheck {
        HostCheck {
            host: "game.example.com".into(),
            port,
            check,
            optional: false,
        }
    }

    /// A server that accepts, answers in plain text and hangs up.
    fn plain_server() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let _ = stream.write_all(b"not tls");
            }
        });
        address
    }

    #[test]
    fn stops_at_the_step_that_fails() {
        let reach = Reach::new(None).unwrap();
        let address = plain_server();
        let tcp = target(address.port(), CheckType::Tcp);
        assert!(matches!(
            reach.visit(address, &tcp),
            HostResult::Reached { status: None, .. }
        ));
        let tls = target(address.port(), CheckType::Tls);
        assert_eq!(reach.visit(address, &tls), HostResult::Failed(Failure::Tls));
    }
}
