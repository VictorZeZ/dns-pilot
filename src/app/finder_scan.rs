//! Checks every game host through every DNS, off the UI thread.
use super::reach::Reach;
use crate::domain::{HostCheck, HostResult, Link, PARALLEL};
use crate::platform::DnsBackend;
use eframe::egui;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

/// One DNS to try: its preferred server first.
pub struct Candidate {
    pub name: String,
    pub servers: Vec<IpAddr>,
}

pub enum Event {
    Started {
        link: Option<Link>,
        total: usize,
    },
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
    let total = hosts.len() * candidates.len();
    let _ = tx.send(Event::Started { link, total });
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..PARALLEL.min(total) {
            scope.spawn(|| {
                loop {
                    let job = next.fetch_add(1, Ordering::Relaxed);
                    if job >= total || stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let (candidate, host) = (job / hosts.len(), job % hosts.len());
                    let result = reach.check(&candidates[candidate].servers, &hosts[host]);
                    let event = Event::Checked {
                        candidate,
                        host,
                        result,
                    };
                    if tx.send(event).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        }
    });
}
