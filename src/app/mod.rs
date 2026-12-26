mod scan;
mod scanner;
mod state;
mod store;
mod updater;
mod worker;

use scanner::Plan;
pub use scanner::ScannerState;
pub use state::{Action, AppState, Notice, Page, Slot};
pub use updater::UpdateStatus;

use crate::platform::DnsBackend;
use eframe::egui;
use std::sync::{Arc, mpsc};
use worker::{Job, Outcome};

pub struct DnsApp {
    state: AppState,
    backend: Arc<dyn DnsBackend>,
    pending: Option<mpsc::Receiver<Outcome>>,
}

impl DnsApp {
    pub fn new(ctx: egui::Context, backend: Arc<dyn DnsBackend>) -> Self {
        let mut app = Self {
            state: AppState::default(),
            backend,
            pending: None,
        };
        ctx.set_theme(crate::ui::theme::preference(app.state.settings.theme));
        crate::update::cleanup();
        if app.state.settings.check_on_startup {
            app.state.updater.check(&ctx);
        }
        app.dispatch(&ctx, Action::Refresh);
        app
    }

    fn dispatch(&mut self, ctx: &egui::Context, action: Action) {
        let job = match action {
            Action::CheckUpdate => return self.state.updater.check(ctx),
            Action::DownloadUpdate => {
                // The progress is on the settings page, wherever this was asked from.
                self.state.page = Page::Settings;
                self.state.showing_log = false;
                return self.state.updater.download(ctx);
            }
            Action::CancelDownload => return self.state.updater.cancel(),
            Action::SkipUpdate => {
                let version = self.state.updater.pending_version().map(str::to_owned);
                self.state.settings.skipped_version = version;
                return self.state.save_settings();
            }
            Action::InstallUpdate => return self.install_update(ctx),
            Action::SetTheme(theme) => {
                ctx.set_theme(crate::ui::theme::preference(theme));
                self.state.settings.theme = theme;
                return self.state.save_settings();
            }
            Action::SetStartupCheck(on) => {
                self.state.settings.check_on_startup = on;
                return self.state.save_settings();
            }
            Action::Paste(slot) => {
                let text = arboard::Clipboard::new().and_then(|mut c| c.get_text());
                return self.state.paste(slot, &text.unwrap_or_default());
            }
            Action::Refresh => Job::Refresh,
            Action::Apply => match self.state.config() {
                Ok(config) => Job::Apply(vec![config]),
                Err(e) => return self.state.notice = Some(Notice::Error(e)),
            },
            Action::ApplySelected => match self.state.scanner.plan() {
                Some(Plan::Set(configs)) => Job::ApplyDirect(configs),
                Some(Plan::Reset(families)) => Job::ResetDirect(families),
                None => return,
            },
            Action::Clear => Job::Clear,
            Action::StartScan => return self.start_scan(ctx),
            Action::StopScan => {
                crate::journal::add("Test stopped");
                return self.state.scanner.finish();
            }
            Action::AddProvider => {
                if let Err(error) = self.state.scanner.add() {
                    self.state.scanner.form.error = Some(error);
                }
                return;
            }
            Action::RemoveProvider(name) => {
                if let Err(message) = self.state.scanner.remove(&name) {
                    self.state.notice = Some(Notice::Error(message));
                }
                return;
            }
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

    fn install_update(&mut self, ctx: &egui::Context) {
        let UpdateStatus::Ready(installer) = &self.state.updater.status else {
            return;
        };
        match installer.run() {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => {
                let message = format!("Could not start the update: {e}");
                crate::journal::add(format!("Error: {message}"));
                self.state.page = Page::Settings;
                self.state.notice = Some(Notice::Error(message));
            }
        }
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        let scanner = &mut self.state.scanner;
        let targets = scanner.targets();
        scanner.clear_results();
        scanner.total = targets.len();
        crate::journal::add("DNS test started");
        let backend = self.backend.clone();
        scanner.scan = Some(scan::start(ctx.clone(), backend, targets, scanner.depth));
        self.state.notice = None;
    }

    fn poll(&mut self) {
        if self.state.scanner.poll() {
            crate::journal::add("Test finished");
        }
        self.state.updater.poll();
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

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll();
        let page = self.state.page;
        let action = crate::ui::show(ui, &mut self.state);
        // A VPN or cable may have changed since the scanner was last open.
        let entered = page != self.state.page && self.state.page == Page::Scanner;
        if let Some(action) = action {
            self.dispatch(&ctx, action);
        } else if entered && self.pending.is_none() {
            self.dispatch(&ctx, Action::Refresh);
        }
    }
}
