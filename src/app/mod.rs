mod state;
mod worker;

pub use state::{Action, AppState, Notice};

use crate::platform::DnsBackend;
use eframe::egui;
use std::sync::{mpsc, Arc};
use worker::{Job, Outcome};

pub struct DnsApp {
    state: AppState,
    backend: Arc<dyn DnsBackend>,
    pending: Option<mpsc::Receiver<Outcome>>,
}

impl DnsApp {
    pub fn new(ctx: egui::Context, backend: Arc<dyn DnsBackend>) -> Self {
        let mut app = Self { state: AppState::default(), backend, pending: None };
        app.dispatch(&ctx, Action::Refresh);
        app
    }

    fn dispatch(&mut self, ctx: &egui::Context, action: Action) {
        let job = match action {
            Action::Paste(field) => {
                let text = arboard::Clipboard::new().and_then(|mut c| c.get_text());
                return self.state.paste(field, &text.unwrap_or_default());
            }
            Action::Refresh => Job::Refresh,
            Action::Apply => match self.state.config() {
                Ok(config) => Job::Apply(config),
                Err(e) => return self.state.notice = Some(Notice::Error(e)),
            },
            Action::Clear => Job::Clear,
        };
        self.state.busy = true;
        self.state.notice = None;
        self.pending = Some(worker::spawn(
            ctx.clone(),
            self.backend.clone(),
            self.state.selected.clone(),
            job,
        ));
    }

    fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        match rx.try_recv() {
            Ok(outcome) => self.state.absorb(outcome),
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.state.notice = Some(Notice::Error("The background task stopped.".into()));
            }
        }
        self.state.busy = false;
        self.pending = None;
    }
}

impl eframe::App for DnsApp {
    // Transparent background so the rounded corners and shadow are visible.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        if let Some(action) = crate::ui::show(ctx, &mut self.state) {
            self.dispatch(ctx, action);
        }
    }
}
