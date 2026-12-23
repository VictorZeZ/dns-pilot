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
    update_check: mpsc::Receiver<Option<crate::update::Ready>>,
}

impl DnsApp {
    pub fn new(ctx: egui::Context, backend: Arc<dyn DnsBackend>) -> Self {
        let mut app = Self { state: AppState::default(), backend, pending: None, update_check: crate::update::start(ctx.clone()) };
        app.dispatch(&ctx, Action::Refresh);
        app
    }

    fn dispatch(&mut self, ctx: &egui::Context, action: Action) {
        let job = match action {
            Action::InstallUpdate => {
                let Some(update) = &self.state.update else { return };
                match update.install() {
                    Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(e) => {
                        let message = format!("Could not start the update: {e}");
                        self.state.notice = Some(Notice::Error(message));
                    }
                }
                return;
            }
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
        if let Ok(Some(ready)) = self.update_check.try_recv() {
            self.state.update = Some(ready);
        }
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
