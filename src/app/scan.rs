//! Probes many DNS servers at once, off the UI thread.
use crate::domain::{Depth, PARALLEL, Stats, dns_query, is_dns_answer};
use eframe::egui;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const DNS_PORT: u16 = 53;
const PAUSE: Duration = Duration::from_millis(100);
/// A server silent this many times in a row from the start is given up on.
const GIVE_UP_AFTER: usize = 3;

/// A running scan. Dropping it stops the workers.
pub struct Scan {
    pub results: mpsc::Receiver<(IpAddr, Stats)>,
    stop: Arc<AtomicBool>,
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn start(ctx: egui::Context, targets: Vec<IpAddr>, depth: Depth) -> Scan {
    let (tx, results) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let shared = stop.clone();
    std::thread::spawn(move || {
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..PARALLEL.min(targets.len()) {
                scope.spawn(|| {
                    while let Some(ip) = targets.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let stats = probe(*ip, depth, &shared);
                        if shared.load(Ordering::Relaxed) || tx.send((*ip, stats)).is_err() {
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
    Scan { results, stop }
}

fn connect(ip: IpAddr) -> std::io::Result<UdpSocket> {
    let any: IpAddr = if ip.is_ipv4() {
        Ipv4Addr::UNSPECIFIED.into()
    } else {
        Ipv6Addr::UNSPECIFIED.into()
    };
    let socket = UdpSocket::bind(SocketAddr::new(any, 0))?;
    socket.connect(SocketAddr::new(ip, DNS_PORT))?;
    Ok(socket)
}

/// Round trip of one query in milliseconds, or None if it was lost.
fn ask(socket: &UdpSocket, id: u16, sample: u32, timeout: Duration) -> Option<f32> {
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

fn probe(ip: IpAddr, depth: Depth, stop: &AtomicBool) -> Stats {
    // No route (for example no IPv6) counts as every probe lost.
    let Ok(socket) = connect(ip) else {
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
