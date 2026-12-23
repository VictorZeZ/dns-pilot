use super::{header, theme, widgets};
use crate::app::{Action, AppState, Notice};
use crate::domain::IpFamily;
use crate::journal;
use eframe::egui::{self, RichText, Ui, include_image};

/// Draws the window and returns what the user asked for, if anything.
pub fn show(ctx: &egui::Context, state: &mut AppState) -> Option<Action> {
    let mut action = None;
    let window = egui::Frame::none()
        .fill(theme::BG)
        .rounding(14.0_f32)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .shadow(egui::epaint::Shadow {
            offset: egui::vec2(0.0, 3.0),
            blur: 12.0,
            spread: 0.0,
            color: egui::Color32::from_black_alpha(110),
        })
        .outer_margin(12.0_f32)
        .inner_margin(1.0_f32);
    egui::CentralPanel::default().frame(window).show(ctx, |ui| {
        header::show(ui, state, &mut action);
        let body = ui.available_rect_before_wrap();
        ui.allocate_rect(body, egui::Sense::hover());
        let t = ui.ctx().animate_bool_with_time(ui.id().with("page"), state.show_logs, theme::PAGE);
        let slide = t * t * (3.0 - 2.0 * t) * body.width();
        if t < 1.0 {
            page(ui, body, -slide, "main", |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    widgets::card(ui, |ui| adapter(ui, state, &mut action));
                    widgets::card(ui, |ui| editor(ui, state, &mut action));
                    feedback(ui, state);
                });
            });
        }
        if t > 0.0 {
            page(ui, body, body.width() - slide, "logs", logs);
        }
    });
    action
}

/// Places a full page at a horizontal offset, clipped to the window body.
fn page(ui: &mut Ui, body: egui::Rect, x: f32, id: &str, content: impl FnOnce(&mut Ui)) {
    let rect = body.shrink(18.0).translate(egui::vec2(x, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.set_clip_rect(body.intersect(ui.clip_rect()));
    child.push_id(id, content);
}

fn logs(ui: &mut Ui) {
    let lines = journal::lines();
    ui.label(RichText::new("Activity log").size(20.0).strong().color(theme::TEXT));
    ui.label(RichText::new(concat!("Version ", env!("CARGO_PKG_VERSION"))).color(theme::MUTED));
    if let Some(repo) = crate::update::REPOSITORY {
        ui.hyperlink_to("Download from GitHub", format!("https://github.com/{repo}/releases/latest"));
    }
    ui.horizontal(|ui| {
        if widgets::button(ui, "Copy", theme::SURFACE, 90.0, !lines.is_empty()) {
            ui.output_mut(|o| o.copied_text = lines.join("\n"));
        }
        if widgets::button(ui, "Clear log", theme::SURFACE, 100.0, !lines.is_empty()) {
            journal::clear();
        }
    });
    egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink(false).show(ui, |ui| {
        for line in &lines {
            let color = if line.contains("Error:") { theme::DANGER } else { theme::MUTED };
            ui.label(RichText::new(line).monospace().color(color));
        }
    });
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
    if let Some(name) = widgets::dropdown(ui, &state.adapters, state.selected.as_deref(), state.current.as_deref()) {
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
        state.paste_error = None;
    }

    let (first, second) = state.family.example();
    let labels = ["Preferred DNS", "Alternate DNS (optional)"];
    for (i, (label, hint)) in labels.into_iter().zip([first, second]).enumerate() {
        let value = &mut state.inputs[state.family as usize][i];
        let (paste, changed) = widgets::field(ui, label, value, hint);
        if paste {
            *action = Some(Action::Paste(i));
        }
        if changed {
            state.paste_error = None;
        }
        if let Some((_, message)) = state.paste_error.as_ref().filter(|(field, _)| *field == i) {
            ui.label(RichText::new(message).color(theme::DANGER));
        }
    }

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
