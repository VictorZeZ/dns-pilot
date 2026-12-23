use super::{theme, widgets};
use crate::app::{Action, AppState};
use eframe::egui::{self, Align, Image, Layout, Rounding, Sense, Ui, ViewportCommand, include_image};

/// Custom title bar that replaces the Windows one.
pub fn show(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let ctx = ui.ctx().clone();
    let top = Rounding { nw: 13.0, ne: 13.0, sw: 0.0, se: 0.0 };
    let frame = egui::Frame::none().fill(theme::SURFACE).rounding(top).inner_margin(egui::Margin::symmetric(12.0, 8.0));
    frame.show(ui, |ui| {
        let bar = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 36.0));
        // Registered first, so the window buttons on top still receive clicks.
        if ui.interact(bar, ui.id().with("drag"), Sense::click_and_drag()).is_pointer_button_down_on()
            && ui.input(|i| i.pointer.primary_pressed())
        {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        ui.horizontal(|ui| {
            ui.set_height(36.0);
            ui.add(
                Image::new(include_image!("../../assets/logo.svg"))
                    .tint(theme::ACCENT)
                    .fit_to_exact_size(egui::vec2(22.0, 22.0)),
            );
            ui.add(egui::Label::new(egui::RichText::new("DNS Pilot").strong().color(theme::TEXT)).selectable(false));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let close = include_image!("../../assets/close.svg");
                if widgets::icon_button(ui, close, "Close", theme::DANGER, 0.0) {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                let minimize = include_image!("../../assets/minimize.svg");
                if widgets::icon_button(ui, minimize, "Minimize", theme::FIELD, 0.0) {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                if let Some(update) = &state.update {
                    let hint = format!("Install version {} and restart", update.version);
                    let ready = !state.busy;
                    ui.scope(|ui| {
                        if widgets::button(ui, "Update", theme::ACCENT, 76.0, ready) {
                            *action = Some(Action::InstallUpdate);
                        }
                    })
                    .response
                    .on_hover_text(hint);
                }
                let logs = include_image!("../../assets/logs.svg");
                let label = if state.show_logs { "Back to DNS" } else { "Activity log" };
                if widgets::icon_button(ui, logs, label, theme::ACCENT, 0.0) {
                    state.show_logs = !state.show_logs;
                }
            });
        });
    });
}
