use super::theme;
use eframe::egui::{self, Button, Color32, RichText, Stroke, Ui};

pub fn card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    egui::Frame::none()
        .fill(theme::SURFACE)
        .rounding(12.0)
        .inner_margin(16.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

pub fn button(text: &str, fill: Color32, width: f32) -> Button<'_> {
    Button::new(RichText::new(text).color(theme::TEXT).strong())
        .fill(fill)
        .stroke(Stroke::NONE)
        .min_size(egui::vec2(width, 38.0))
}

pub fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) {
    let label = ui.label(RichText::new(label).color(theme::MUTED));
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .font(egui::TextStyle::Monospace)
            .margin(egui::Margin::symmetric(10.0, 9.0))
            .desired_width(f32::INFINITY),
    )
    .labelled_by(label.id);
}
