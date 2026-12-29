//! Probes many DNS servers at once, off the UI thread.
use crate::domain::{Depth, Link, PARALLEL, Stats, dns_query, is_dns_answer};
use crate::platform::{self, DnsBackend};
use eframe::egui;
use socket2::SockRef;
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const DNS_PORT: u16 = 53;
const PAUSE: Duration = Duration::from_millis(100);
/// A server silent this many times in a row from the start is given up on.
const GIVE_UP_AFTER: usize = 3;

pub enum Event {
    Started { link: Option<Link>, total: usize },
    Result(IpAddr, Stats),
}

/// A running scan. Dropping it stops the workers.
pub struct Scan {
    pub events: mpsc::Receiver<Event>,
    stop: Arc<AtomicBool>,
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Tests the listed addresses plus whatever the connection uses right now.
pub fn start(
    ctx: egui::Context,
    backend: Arc<dyn DnsBackend>,
    mut targets: Vec<IpAddr>,
    depth: Depth,
) -> Scan {
    let (tx, events) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let shared = stop.clone();
    std::thread::spawn(move || {
        let link = backend.direct_link();
        if let Some(link) = &link {
            let manual = link.manual.v4.iter().chain(&link.manual.v6);
            targets.extend(manual.filter_map(|s| s.parse::<IpAddr>().ok()));
            targets.extend(&link.automatic);
        }
        let mut seen = HashSet::new();
        targets.retain(|ip| seen.insert(*ip));
        let index = link.as_ref().map(|l| l.index);
        let total = targets.len();
        // A send error only means the window has already closed.
        let _ = tx.send(Event::Started { link, total });
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..PARALLEL.min(targets.len()) {
                scope.spawn(|| {
                    while let Some(ip) = targets.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let stats = probe(*ip, index, depth, &shared);
                        let stopped = shared.load(Ordering::Relaxed);
                        if stopped || tx.send(Event::Result(*ip, stats)).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                });
            }
        });
        // Lets the UI notice that the channel has closed.
        drop(tx);
        ctx.request_repaint();
    });
    Scan { events, stop }
}

/// A UDP socket to a DNS server that stays on the given adapter.
pub(super) fn connect(ip: IpAddr, index: Option<u32>) -> std::io::Result<UdpSocket> {
    let any: IpAddr = if ip.is_ipv4() {
        Ipv4Addr::UNSPECIFIED.into()
    } else {
        Ipv6Addr::UNSPECIFIED.into()
    };
    let socket = UdpSocket::bind(SocketAddr::new(any, 0))?;
    if let Some(index) = index {
        platform::use_interface(&SockRef::from(&socket), index, ip.is_ipv6())?;
    }
    let target = match ip {
        // A router's link-local address is meaningless without its interface.
        IpAddr::V6(v6) if v6.is_unicast_link_local() => {
            SocketAddrV6::new(v6, DNS_PORT, 0, index.unwrap_or(0)).into()
        }
        _ => SocketAddr::new(ip, DNS_PORT),
    };
    socket.connect(target)?;
    Ok(socket)
}

/// Round trip of one query in milliseconds, or None if it was lost.
pub(super) fn ask(socket: &UdpSocket, id: u16, sample: u32, timeout: Duration) -> Option<f32> {
    let sent = Instant::now();
    socket.send(&dns_query(id, sample)).ok()?;
    let mut reply = [0_u8; 512];
    loop {
        let left = timeout
            .checked_sub(sent.elapsed())
            .filter(|d| !d.is_zero())?;
        socket.set_read_timeout(Some(left)).ok()?;
        let length = socket.recv(&mut reply).ok()?;
        // A late reply to an earlier query has another id; keep waiting.
        if is_dns_answer(id, &reply[..length]) {
            return Some(sent.elapsed().as_secs_f32() * 1000.0);
        }
    }
}

pub(super) fn probe(ip: IpAddr, index: Option<u32>, depth: Depth, stop: &AtomicBool) -> Stats {
    // No route (for example no IPv6) counts as every probe lost.
    let Ok(socket) = connect(ip, index) else {
        return Stats::from_samples(&vec![None; depth.samples() as usize]);
    };
    let mut samples = Vec::new();
    for sample in 0..depth.samples() {
        let silent = samples.len() >= GIVE_UP_AFTER && samples.iter().all(Option::is_none);
        if silent || stop.load(Ordering::Relaxed) {
            break;
        }
        let id = socket.local_addr().map_or(0, |a| a.port()) ^ sample as u16;
        samples.push(ask(&socket, id, sample, depth.timeout()));
        std::thread::sleep(PAUSE);
    }
    Stats::from_samples(&samples)
}
