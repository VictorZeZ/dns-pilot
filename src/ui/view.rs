use super::{header, theme, widgets};
use crate::app::{Action, AppState, Notice};
use crate::domain::IpFamily;
use eframe::egui::{self, RichText, Ui, include_image};

/// Draws the screen and returns what the user asked for, if anything.
pub fn show(ctx: &egui::Context, state: &mut AppState) -> Option<Action> {
    header::show(ctx);
    let mut action = None;
    let frame = egui::Frame::none().fill(theme::BG).inner_margin(20.0_f32);
    egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            widgets::card(ui, |ui| adapter(ui, state, &mut action));
            widgets::card(ui, |ui| editor(ui, state, &mut action));
            feedback(ui, state);
        });
    });
    action
}

fn muted(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(theme::MUTED));
}

fn adapter(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    ui.horizontal(|ui| {
        muted(ui, "Network adapter");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let angle = if state.busy {
                ui.ctx().request_repaint();
                ui.input(|i| i.time) as f32 * 6.0
            } else {
                0.0
            };
            let icon = include_image!("../../assets/refresh.svg");
            if widgets::icon_button(ui, icon, "Refresh", theme::FIELD, angle) && !state.busy {
                *action = Some(Action::Refresh);
            }
        });
    });
    if let Some(name) = widgets::dropdown(ui, &state.adapters, state.selected.as_deref()) {
        if !state.busy {
            state.selected = Some(name);
            *action = Some(Action::Refresh);
        }
    }

    if !state.status.is_custom() {
        muted(ui, "No manual DNS is set.");
    }
    for (label, servers) in [("IPv4", &state.status.v4), ("IPv6", &state.status.v6)] {
        if !servers.is_empty() {
            let text = format!("{label}: {}", servers.join(", "));
            ui.label(RichText::new(text).color(theme::SUCCESS));
        }
    }
    let enabled = state.status.is_custom() && !state.busy;
    if widgets::button(ui, "Clear DNS", theme::DANGER, ui.available_width(), enabled) {
        *action = Some(Action::Clear);
    }
}

fn editor(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let families = [IpFamily::V4, IpFamily::V6];
    let labels = families.map(IpFamily::label);
    if let Some(i) = widgets::segmented(ui, labels, state.family as usize) {
        state.family = families[i];
        state.notice = None;
    }

    let (first, second) = state.family.example();
    let [primary, secondary] = &mut state.inputs[state.family as usize];
    widgets::field(ui, "Preferred DNS", primary, first);
    widgets::field(ui, "Alternate DNS (optional)", secondary, second);

    let validation = state.config();
    let typed = state.inputs[state.family as usize].iter().any(|s| !s.is_empty());
    if let (true, Err(message)) = (typed, &validation) {
        ui.label(RichText::new(message).color(theme::DANGER));
    }
    ui.add_space(4.0);
    let ready = validation.is_ok() && state.selected.is_some() && !state.busy;
    if widgets::button(ui, "Apply DNS", theme::ACCENT, ui.available_width(), ready) {
        *action = Some(Action::Apply);
    }
}

fn feedback(ui: &mut Ui, state: &AppState) {
    if let Some(notice) = &state.notice {
        let (text, color) = match notice {
            Notice::Success(t) => (t, theme::SUCCESS),
            Notice::Error(t) => (t, theme::DANGER),
        };
        ui.label(RichText::new(text).color(color));
    }
}
