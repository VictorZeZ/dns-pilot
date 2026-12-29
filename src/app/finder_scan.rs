//! Checks every game host through every DNS, off the UI thread.
use super::reach::Reach;
use super::scan;
use crate::domain::{Depth, HostCheck, HostResult, PARALLEL, Stats};
use crate::platform::DnsBackend;
use eframe::egui;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

/// One DNS to try: its preferred server first.
pub struct Candidate {
    pub servers: Vec<IpAddr>,
}

pub enum Event {
    Started {
        total: usize,
    },
    Measured(IpAddr, Stats),
    /// `candidate` and `host` index the lists given to `start`.
    Checked {
        candidate: usize,
        host: usize,
        result: HostResult,
    },
    Failed(String),
}

/// A running search. Dropping it stops the workers.
pub struct FinderScan {
    pub events: mpsc::Receiver<Event>,
    stop: Arc<AtomicBool>,
}

impl Drop for FinderScan {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn start(
    ctx: egui::Context,
    backend: Arc<dyn DnsBackend>,
    hosts: Vec<HostCheck>,
    candidates: Vec<Candidate>,
) -> FinderScan {
    let (tx, events) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let shared = stop.clone();
    std::thread::spawn(move || {
        run(&ctx, backend.as_ref(), &hosts, &candidates, &tx, &shared);
        // Lets the UI notice that the channel has closed.
        drop(tx);
        ctx.request_repaint();
    });
    FinderScan { events, stop }
}

/// A send error only means nobody is listening any more.
fn run(
    ctx: &egui::Context,
    backend: &dyn DnsBackend,
    hosts: &[HostCheck],
    candidates: &[Candidate],
    tx: &mpsc::Sender<Event>,
    stop: &AtomicBool,
) {
    let link = backend.direct_link();
    let reach = match Reach::new(link.as_ref().map(|l| l.index)) {
        Ok(reach) => reach,
        Err(e) => {
            let _ = tx.send(Event::Failed(format!("Could not prepare the test: {e}")));
            return;
        }
    };
    let index = link.as_ref().map(|l| l.index);
    let total = hosts.len() * candidates.len();
    let _ = tx.send(Event::Started { total });
    let mut servers: Vec<IpAddr> = candidates.iter().flat_map(|c| c.servers.clone()).collect();
    servers.sort_unstable();
    servers.dedup();
    // Pings run first, so that the host checks cannot slow them down.
    parallel(servers.len(), stop, |job| {
        let ip = servers[job];
        let stats = scan::probe(ip, index, Depth::Standard, stop);
        // A stopped probe is cut short and must not be kept.
        if !stop.load(Ordering::Relaxed) {
            let _ = tx.send(Event::Measured(ip, stats));
            ctx.request_repaint();
        }
    });
    parallel(total, stop, |job| {
        let (candidate, host) = (job / hosts.len(), job % hosts.len());
        let result = reach.check(&candidates[candidate].servers, &hosts[host]);
        let _ = tx.send(Event::Checked {
            candidate,
            host,
            result,
        });
        ctx.request_repaint();
    });
}

/// Runs `work` for each job number on a few threads, until done or stopped.
fn parallel(jobs: usize, stop: &AtomicBool, work: impl Fn(usize) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..PARALLEL.min(jobs) {
            scope.spawn(|| {
                loop {
                    let job = next.fetch_add(1, Ordering::Relaxed);
                    if job >= jobs || stop.load(Ordering::Relaxed) {
                        break;
                    }
                    work(job);
                }
            });
        }
    });
}
