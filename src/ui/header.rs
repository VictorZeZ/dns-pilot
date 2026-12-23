use super::{theme, widgets};
use eframe::egui::{self, Align, Image, Layout, Sense, ViewportCommand, include_image};

/// Custom title bar that replaces the Windows one.
pub fn show(ctx: &egui::Context) {
    let frame = egui::Frame::none().fill(theme::SURFACE).inner_margin(egui::Margin::symmetric(12.0, 8.0));
    egui::TopBottomPanel::top("header").frame(frame).show_separator_line(false).show(ctx, |ui| {
        let bar = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 36.0));
        // Registered first, so the window buttons on top still receive clicks.
        if ui.interact(bar, ui.id().with("drag"), Sense::click_and_drag()).drag_started() {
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
            });
        });
    });
}
