//! Appearance, updates and the way to the activity log.
use super::dns_page::{feedback, muted};
use super::widgets::{self, Segment};
use super::{log_page, pager, theme};
use crate::app::{Action, AppState, UpdateStatus};
use crate::domain::{CloseAction, ThemeChoice};
use crate::update::REPOSITORY;
use eframe::egui::{self, RichText, Ui};

pub fn show(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    // The log slides in over the settings, inside this page.
    let area = ui.max_rect().expand(pager::PADDING);
    let index = usize::from(state.showing_log);
    pager::show(ui, area, "settings", index, |ui, i| {
        if i == 0 {
            options(ui, state, action);
        } else {
            log_page::show(ui, &mut state.showing_log);
        }
    });
}

fn options(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    title(ui, "Settings");
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            widgets::card(ui, |ui| appearance(ui, state, action));
            widgets::card(ui, |ui| closing(ui, state, action));
            widgets::card(ui, |ui| updates(ui, state, action));
            widgets::card(ui, |ui| about(ui, state));
            feedback(ui, state);
        });
}

pub fn title(ui: &mut Ui, text: &str) {
    let color = theme::colors().text;
    ui.label(RichText::new(text).size(20.0).strong().color(color));
}

fn appearance(ui: &mut Ui, state: &AppState, action: &mut Option<Action>) {
    muted(ui, "Theme");
    let current = state.settings.theme;
    let segments = ThemeChoice::ALL.map(|t| Segment {
        locked: t == current,
        ..Segment::new(t.label())
    });
    let selected = ThemeChoice::ALL.iter().position(|t| *t == current);
    if let Some(i) = widgets::segmented(ui, &segments, selected.unwrap_or(0)) {
        *action = Some(Action::SetTheme(ThemeChoice::ALL[i]));
    }
}

fn closing(ui: &mut Ui, state: &AppState, action: &mut Option<Action>) {
    muted(ui, "When closing the window");
    let current = state.settings.close_action;
    let segments = CloseAction::ALL.map(|choice| Segment {
        locked: choice == current,
        enabled: state.tray_available || choice != CloseAction::Tray,
        disabled_hint: "The tray icon is not available",
        ..Segment::new(choice.label())
    });
    let selected = CloseAction::ALL.iter().position(|c| *c == current);
    if let Some(i) = widgets::segmented(ui, &segments, selected.unwrap_or(0)) {
        *action = Some(Action::SetOnClose(CloseAction::ALL[i]));
    }
}

fn updates(ui: &mut Ui, state: &AppState, action: &mut Option<Action>) {
    muted(ui, concat!("Version ", env!("CARGO_PKG_VERSION")));
    if REPOSITORY.is_none() {
        muted(ui, "Updates are not available in local builds.");
        return;
    }
    status(ui, state, action);
    let on = state.settings.check_on_startup;
    if widgets::switch(ui, "Check for updates on startup", on) {
        *action = Some(Action::SetStartupCheck(!on));
    }
}

/// What is known about updates, with the one button that moves things on.
fn status(ui: &mut Ui, state: &AppState, action: &mut Option<Action>) {
    let colors = theme::colors();
    let width = ui.available_width();
    let mut line = |text: String, color| {
        ui.label(RichText::new(text).color(color));
    };
    let mut checking = false;
    match &state.updater.status {
        UpdateStatus::Idle => {}
        UpdateStatus::Checking(_) => {
            checking = true;
            line("Checking for updates…".into(), colors.muted);
        }
        UpdateStatus::UpToDate => line("You’re on the latest version.".into(), colors.success),
        UpdateStatus::CheckFailed => line(
            "Couldn’t check for updates. Check your connection.".into(),
            colors.danger,
        ),
        UpdateStatus::Available(release) => {
            let text = format!("Version {} is available.", release.version);
            line(text, colors.text);
            if widgets::button(ui, "Download", colors.accent, width, true) {
                *action = Some(Action::DownloadUpdate);
            }
        }
        UpdateStatus::DownloadFailed(release) => {
            let text = format!("Couldn’t download version {}.", release.version);
            line(text, colors.danger);
            if widgets::button(ui, "Try again", colors.accent, width, true) {
                *action = Some(Action::DownloadUpdate);
            }
        }
        UpdateStatus::Downloading {
            release, progress, ..
        } => {
            line(
                format!("Downloading version {}", release.version),
                colors.text,
            );
            widgets::progress_bar(ui, progress.fraction());
            let detail = format!("{}%, {}", progress.percent(), progress.size_text());
            muted(ui, &detail);
            if widgets::button(ui, "Cancel", colors.field, width, true) {
                *action = Some(Action::CancelDownload);
            }
            return;
        }
        UpdateStatus::Ready(installer) => {
            let text = format!("Version {} is ready to install.", installer.version);
            line(text, colors.success);
            if widgets::button(ui, "Install and restart", colors.accent, width, !state.busy) {
                *action = Some(Action::InstallUpdate);
            }
            return;
        }
    }
    if widgets::button(ui, "Check for updates", colors.field, width, !checking) {
        *action = Some(Action::CheckUpdate);
    }
}

fn about(ui: &mut Ui, state: &mut AppState) {
    let colors = theme::colors();
    let width = ui.available_width();
    if widgets::button(ui, "Activity log", colors.field, width, true) {
        state.showing_log = true;
    }
    if let Some(repo) = REPOSITORY {
        ui.hyperlink_to("DNS Pilot on GitHub", format!("https://github.com/{repo}"));
    }
}
