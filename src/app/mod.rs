mod finder;
mod finder_scan;
mod monitor;
mod reach;
mod scan;
mod scanner;
mod shell;
mod state;
mod store;
mod updater;
mod worker;

pub use finder::{Finder, Findings};
pub use monitor::MatchStatus;
use monitor::Monitor;
use scanner::Plan;
pub use scanner::ScannerState;
pub use shell::{Prompt, TRAY_MENU_TITLE, TrayMenu};
pub use state::{Action, AppState, Notice, Page, Slot, Task};
pub use updater::UpdateStatus;

use crate::domain::{CloseAction, CloseStep};
use crate::platform::{DnsBackend, MainWindow};
use eframe::egui::{self, ViewportCommand};
use shell::Shell;
use std::sync::{Arc, mpsc};
use worker::{Job, Outcome};

pub struct DnsApp {
    state: AppState,
    backend: Arc<dyn DnsBackend>,
    pending: Option<mpsc::Receiver<Outcome>>,
    shell: Shell,
    monitor: Monitor,
}

impl DnsApp {
    pub fn new(ctx: egui::Context, backend: Arc<dyn DnsBackend>, window: MainWindow) -> Self {
        let shell = Shell::new(&ctx, window);
        let mut app = Self {
            state: AppState {
                tray_available: shell.has_tray(),
                ..AppState::default()
            },
            monitor: monitor::start(ctx.clone(), backend.clone()),
            backend,
            pending: None,
            shell,
        };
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
            Action::SetOnClose(choice) => {
                self.state.settings.close_action = choice;
                return self.state.save_settings();
            }
            Action::ChooseClose(choice) => return self.choose_close(ctx, choice),
            Action::ConfirmExit => return self.confirm_exit(ctx),
            Action::DismissPrompt => return self.state.prompt = None,
            Action::OpenWindow => return self.open_window(),
            Action::OpenSettings => {
                self.state.page = Page::Settings;
                self.state.showing_log = false;
                return self.open_window();
            }
            Action::StopTask => {
                return match self.state.running_task() {
                    Some(Task::Test) => self.dispatch(ctx, Action::StopScan),
                    Some(Task::Search) => self.dispatch(ctx, Action::StopSearch),
                    Some(Task::Download) => self.dispatch(ctx, Action::CancelDownload),
                    None => {}
                };
            }
            Action::Exit => return self.exit(ctx),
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
            Action::ApplyFound(dns) => match self.state.finder_plan(dns) {
                Some(Plan::Set(configs)) => Job::ApplyDirect(configs),
                Some(Plan::Reset(families)) => Job::ResetDirect(families),
                None => return,
            },
            Action::StartSearch => return self.start_search(ctx),
            Action::StopSearch => {
                crate::journal::add("Search stopped");
                return self.state.finder.back();
            }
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
            Action::EditProvider(name) => return self.state.scanner.edit(&name),
            Action::RemoveProvider(name) => {
                if let Err(message) = self.state.scanner.remove(&name) {
                    self.state.notice = Some(Notice::Error(message));
                }
                return;
            }
        };
        self.state.busy = true;
        self.state.writing = !matches!(job, Job::Refresh);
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
            // The installer has started, so there is nothing left to ask.
            Ok(()) => self.shell.quit(ctx),
            Err(e) => {
                let message = format!("Could not start the update: {e}");
                crate::journal::add(format!("Error: {message}"));
                self.state.page = Page::Settings;
                self.state.notice = Some(Notice::Error(message));
            }
        }
    }

    fn open_window(&mut self) {
        self.shell.show();
    }

    /// The close button, Alt+F4 or the taskbar.
    fn close_requested(&mut self, ctx: &egui::Context) {
        let settings = &self.state.settings;
        let task = self.state.running_task().is_some();
        let step = settings.close_action.step(self.shell.has_tray(), task);
        self.follow(ctx, step, false);
    }

    /// "Exit" in the tray menu: the user has already chosen to leave.
    fn exit(&mut self, ctx: &egui::Context) {
        let task = self.state.running_task().is_some();
        self.follow(ctx, CloseStep::exit(task), false);
    }

    fn choose_close(&mut self, ctx: &egui::Context, choice: CloseAction) {
        let remember = matches!(self.state.prompt, Some(Prompt::Close { remember: true }));
        self.state.prompt = None;
        let task = self.state.running_task().is_some();
        if choice == CloseAction::Tray {
            if remember {
                self.remember(choice);
            }
            self.follow(ctx, CloseStep::Hide, false);
        } else {
            self.follow(ctx, CloseStep::exit(task), remember);
        }
    }

    /// `remember` stores "Exit" once leaving is certain.
    fn follow(&mut self, ctx: &egui::Context, step: CloseStep, remember: bool) {
        match step {
            CloseStep::Choose => self.ask(Prompt::Close { remember: false }),
            CloseStep::ConfirmStop => self.ask(Prompt::StopTask { remember }),
            CloseStep::Hide => {
                self.state.prompt = None;
                self.shell.hide();
            }
            CloseStep::Exit => {
                if remember {
                    self.remember(CloseAction::Exit);
                }
                self.shell.quit(ctx);
            }
        }
    }

    /// Questions are drawn inside the window, so it has to be visible.
    fn ask(&mut self, prompt: Prompt) {
        // A repeated close must not reset the choices already on screen.
        self.state.prompt.get_or_insert(prompt);
        self.shell.show();
    }

    fn confirm_exit(&mut self, ctx: &egui::Context) {
        if let Some(Prompt::StopTask { remember }) = self.state.prompt.take() {
            self.follow(ctx, CloseStep::Exit, remember);
        }
    }

    fn remember(&mut self, choice: CloseAction) {
        self.state.settings.close_action = choice;
        self.state.save_settings();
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

    fn start_search(&mut self, ctx: &egui::Context) {
        if self.state.running_task().is_some() {
            return;
        }
        let candidates = self.state.scanner.candidates();
        self.state.notice = None;
        crate::journal::add("Game search started");
        self.state
            .finder
            .start(ctx.clone(), self.backend.clone(), candidates);
    }

    fn poll(&mut self) {
        while let Ok(sample) = self.monitor.samples.try_recv() {
            self.state.ping_ms = sample.ping_ms;
            self.state.match_status = sample.match_status;
        }
        if self.state.finder.poll() {
            crate::journal::add("Game search finished");
        }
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
        self.state.writing = false;
        self.pending = None;
    }
}

impl eframe::App for DnsApp {
    // Transparent background so the rounded corners and shadow are visible.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    /// Runs even while the window is hidden, so background work keeps going.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        self.shell.prepare_menu_window();
        if ctx.input(|i| i.viewport().close_requested()) && !self.shell.is_quitting() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.close_requested(ctx);
        }
        if let Some(menu) = self.shell.menu_request(ctx) {
            self.state.tray_menu = Some(menu);
            // The menu shows the current DNS, which may have changed meanwhile.
            if self.pending.is_none() {
                self.dispatch(ctx, Action::Refresh);
            }
        }
        // A DNS change in progress is finished before leaving.
        self.shell.finish_quit(ctx, self.pending.is_none());
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let page = self.state.page;
        let action = crate::ui::show(ui, &mut self.state);
        // A VPN or cable may have changed since the page was last open.
        let entered =
            page != self.state.page && matches!(self.state.page, Page::Scanner | Page::Finder);
        if let Some(action) = action {
            self.dispatch(&ctx, action);
        } else if entered && self.pending.is_none() {
            self.dispatch(&ctx, Action::Refresh);
        }
    }
}
