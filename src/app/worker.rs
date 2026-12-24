use crate::domain::{DnsConfig, DnsStatus};
use crate::error::Result;
use crate::platform::DnsBackend;
use eframe::egui;
use std::sync::{Arc, mpsc};

pub enum Job {
    Refresh,
    /// One entry per IP family to set.
    Apply(Vec<DnsConfig>),
    Clear,
}

pub struct Outcome {
    pub adapters: Vec<String>,
    pub selected: Option<String>,
    pub current: Option<String>,
    pub status: DnsStatus,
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

fn run(backend: &dyn DnsBackend, selected: Option<String>, job: Job) -> Outcome {
    let mut result = match (&job, &selected) {
        (Job::Apply(configs), Some(a)) => configs
            .iter()
            .try_for_each(|config| backend.apply(a, config))
            .map(|_| Some("DNS applied.")),
        (Job::Clear, Some(a)) => backend.clear(a).map(|_| Some("DNS cleared.")),
        _ => Ok(None),
    };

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
        result,
    }
}
