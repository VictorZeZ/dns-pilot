use crate::domain::{DnsConfig, DnsStatus, IpFamily, Link};
use crate::error::{Error, Result};
use crate::platform::DnsBackend;
use eframe::egui;
use std::sync::{Arc, mpsc};

pub enum Job {
    Refresh,
    /// One entry per IP family to set.
    Apply(Vec<DnsConfig>),
    Clear,
    /// Like `Apply`, but on the physical adapter the scanner tests.
    ApplyDirect(Vec<DnsConfig>),
    ResetDirect(Vec<IpFamily>),
}

pub struct Outcome {
    pub adapters: Vec<String>,
    pub selected: Option<String>,
    pub current: Option<String>,
    pub status: DnsStatus,
    pub link: Option<Link>,
    pub result: Result<Option<&'static str>>,
}

/// Runs system calls off the UI thread so the window never freezes.
pub fn spawn(
    ctx: egui::Context,
    backend: Arc<dyn DnsBackend>,
    selected: Option<String>,
    job: Job,
) -> mpsc::Receiver<Outcome> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        // A send error only means the window has already closed.
        let _ = tx.send(run(backend.as_ref(), selected, job));
        ctx.request_repaint();
    });
    rx
}

fn apply(backend: &dyn DnsBackend, adapter: &str, configs: &[DnsConfig]) -> Result<()> {
    configs
        .iter()
        .try_for_each(|config| backend.apply(adapter, config))
}

/// Looked up at the moment of writing, so it is never a stale adapter.
fn direct_adapter(backend: &dyn DnsBackend) -> Result<String> {
    let link = backend.direct_link();
    link.map(|l| l.name)
        .ok_or_else(|| Error::Command("No internet connection found.".into()))
}

fn perform(
    backend: &dyn DnsBackend,
    selected: Option<&str>,
    job: &Job,
) -> Result<Option<&'static str>> {
    const APPLIED: Option<&str> = Some("DNS applied.");
    const CLEARED: Option<&str> = Some("DNS cleared.");
    match (job, selected) {
        (Job::Apply(configs), Some(a)) => apply(backend, a, configs).map(|_| APPLIED),
        (Job::Clear, Some(a)) => backend
            .clear(a, &[IpFamily::V4, IpFamily::V6])
            .map(|_| CLEARED),
        (Job::ApplyDirect(configs), _) => {
            apply(backend, &direct_adapter(backend)?, configs).map(|_| APPLIED)
        }
        (Job::ResetDirect(families), _) => backend
            .clear(&direct_adapter(backend)?, families)
            .map(|_| CLEARED),
        _ => Ok(None),
    }
}

fn run(backend: &dyn DnsBackend, selected: Option<String>, job: Job) -> Outcome {
    let mut result = perform(backend, selected.as_deref(), &job);

    let adapters = backend.adapters().unwrap_or_else(|e| {
        result = Err(e);
        Vec::new()
    });
    let current = backend.current_adapter();
    let selected = selected
        .filter(|a| adapters.contains(a))
        .or_else(|| current.clone())
        .or_else(|| adapters.first().cloned());
    let status = match &selected {
        Some(a) => backend.status(a).unwrap_or_else(|e| {
            result = Err(e);
            DnsStatus::default()
        }),
        None => DnsStatus::default(),
    };

    Outcome {
        adapters,
        selected,
        current,
        status,
        link: backend.direct_link(),
        result,
    }
}
