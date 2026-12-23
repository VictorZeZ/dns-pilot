use super::{theme, widgets};
use crate::app::{Action, AppState, Notice};
use crate::domain::IpFamily;
use eframe::egui::{self, RichText, Ui};

/// Draws the screen and returns what the user asked for, if anything.
pub fn show(ctx: &egui::Context, state: &mut AppState) -> Option<Action> {
    let mut action = None;
    let frame = egui::Frame::none().fill(theme::BG).inner_margin(20.0);
    egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(RichText::new("DNS Pilot").size(26.0).strong().color(theme::TEXT));
            ui.label(RichText::new("Choose a network and set its DNS servers.").color(theme::MUTED));
            ui.add_space(8.0);
            ui.add_enabled_ui(!state.busy, |ui| {
                widgets::card(ui, |ui| adapter_picker(ui, state, &mut action));
                widgets::card(ui, |ui| editor(ui, state, &mut action));
            });
            feedback(ui, state);
        });
    });
    action
}

fn adapter_picker(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    ui.label(RichText::new("Network adapter").color(theme::MUTED));
    ui.horizontal(|ui| {
        let current = state.selected.clone().unwrap_or_else(|| "No active adapter".into());
        egui::ComboBox::from_id_salt("adapter")
            .width(ui.available_width() - 90.0)
            .selected_text(current)
            .show_ui(ui, |ui| {
                for name in &state.adapters {
                    let chosen = state.selected.as_ref() == Some(name);
                    if ui.selectable_label(chosen, name).clicked() {
                        state.selected = Some(name.clone());
                        *action = Some(Action::Refresh);
                    }
                }
            });
        if ui.button("Refresh").clicked() {
            *action = Some(Action::Refresh);
        }
    });

    if state.status.is_custom() {
        for (label, servers) in [("IPv4", &state.status.v4), ("IPv6", &state.status.v6)] {
            if !servers.is_empty() {
                let text = format!("{label}: {}", servers.join(", "));
                ui.label(RichText::new(text).color(theme::SUCCESS));
            }
        }
        let clear = widgets::button("Clear DNS", theme::DANGER.gamma_multiply(0.7), ui.available_width());
        if ui.add(clear).on_hover_text("Return IPv4 and IPv6 DNS to automatic").clicked() {
            *action = Some(Action::Clear);
        }
    } else if state.selected.is_some() {
        ui.label(RichText::new("DNS is set automatically.").color(theme::MUTED));
    }
}

fn editor(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        for family in [IpFamily::V4, IpFamily::V6] {
            let fill = if state.family == family { theme::ACCENT } else { theme::FIELD };
            if ui.add(widgets::button(family.label(), fill, width)).clicked() {
                state.family = family;
                state.notice = None;
            }
        }
    });

    let (first, second) = state.family.example();
    let [primary, secondary] = &mut state.inputs[state.family as usize];
    widgets::field(ui, "Preferred DNS", primary, first);
    widgets::field(ui, "Alternate DNS (optional)", secondary, second);

    let validation = state.config();
    // Stay quiet until the user has typed something.
    let typed = state.inputs[state.family as usize].iter().any(|s| !s.is_empty());
    if let (true, Err(message)) = (typed, &validation) {
        ui.label(RichText::new(message).color(theme::DANGER));
    }
    ui.add_space(4.0);
    let ready = validation.is_ok() && state.selected.is_some();
    let apply = widgets::button("Apply DNS", theme::ACCENT, ui.available_width());
    if ui.add_enabled(ready, apply).clicked() {
        *action = Some(Action::Apply);
    }
}

fn feedback(ui: &mut Ui, state: &AppState) {
    if state.busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Working…");
        });
    } else if let Some(notice) = &state.notice {
        let (text, color) = match notice {
            Notice::Success(t) => (t, theme::SUCCESS),
            Notice::Error(t) => (t, theme::DANGER),
        };
        ui.label(RichText::new(text).color(color));
    }
}
