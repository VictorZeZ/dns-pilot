use super::{theme, widgets};
use crate::app::{Action, AppState, Notice, Slot};
use crate::domain::IpFamily;
use eframe::egui::{self, RichText, Ui, include_image};

pub fn show(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        widgets::card(ui, |ui| adapter(ui, state, action));
        widgets::card(ui, |ui| editor(ui, state, action));
        feedback(ui, state);
    });
}

pub fn muted(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(theme::colors().muted));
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
            if widgets::icon_button(
                ui,
                icon,
                "Refresh",
                theme::colors().field,
                angle,
                !state.busy,
            ) {
                *action = Some(Action::Refresh);
            }
        });
    });
    let picked = widgets::dropdown(
        ui,
        &state.adapters,
        state.selected.as_deref(),
        state.current.as_deref(),
    );
    if let Some(name) = picked.filter(|_| !state.busy) {
        state.selected = Some(name);
        *action = Some(Action::Refresh);
    }

    if !state.status.is_custom() {
        muted(ui, "No manual DNS is set.");
    }
    for (label, servers) in [("IPv4", &state.status.v4), ("IPv6", &state.status.v6)] {
        if !servers.is_empty() {
            let text = format!("{label}: {}", servers.join(", "));
            ui.label(RichText::new(text).color(theme::colors().success));
        }
    }
    let enabled = state.status.is_custom() && !state.busy;
    if widgets::button(
        ui,
        "Clear DNS",
        theme::colors().danger,
        ui.available_width(),
        enabled,
    ) {
        *action = Some(Action::Clear);
    }
}

fn editor(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let families = [IpFamily::V4, IpFamily::V6];
    let segments = families.map(|f| widgets::Segment {
        locked: f == state.family,
        ..widgets::Segment::new(f.label())
    });
    if let Some(i) = widgets::segmented(ui, &segments, state.family as usize) {
        state.family = families[i];
        state.notice = None;
        state.paste_error = None;
    }

    let (first, second) = state.family.example();
    let labels = ["Preferred DNS", "Alternate DNS (optional)"];
    for (i, (label, hint)) in labels.into_iter().zip([first, second]).enumerate() {
        let value = &mut state.inputs[state.family as usize][i];
        let (paste, changed) = widgets::field(ui, label, value, hint);
        if paste {
            *action = Some(Action::Paste(Slot::Dns(i)));
        }
        if changed {
            state.paste_error = None;
        }
        if let Some((_, message)) = state
            .paste_error
            .as_ref()
            .filter(|(slot, _)| *slot == Slot::Dns(i))
        {
            ui.label(RichText::new(message).color(theme::colors().danger));
        }
    }

    let validation = state.config();
    let typed = state.inputs[state.family as usize]
        .iter()
        .any(|s| !s.is_empty());
    if let (true, Err(message)) = (typed, &validation) {
        ui.label(RichText::new(message).color(theme::colors().danger));
    }
    ui.add_space(4.0);
    let ready = validation.is_ok() && state.selected.is_some() && !state.busy;
    if widgets::button(
        ui,
        "Apply DNS",
        theme::colors().accent,
        ui.available_width(),
        ready,
    ) {
        *action = Some(Action::Apply);
    }
}

pub fn feedback(ui: &mut Ui, state: &AppState) {
    if let Some(notice) = &state.notice {
        let (text, color) = match notice {
            Notice::Success(t) => (t, theme::colors().success),
            Notice::Error(t) => (t, theme::colors().danger),
        };
        ui.label(RichText::new(text).color(color));
    }
}
