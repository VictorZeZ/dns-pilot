use super::settings_page::title;
use super::{theme, widgets};
use crate::journal;
use eframe::egui::{self, RichText, Ui};

pub fn show(ui: &mut Ui, open: &mut bool) {
    let lines = journal::lines();
    ui.horizontal(|ui| {
        let back = egui::include_image!("../../assets/back.svg");
        if widgets::icon_button(ui, back, "Back", theme::colors().surface, 0.0) {
            *open = false;
        }
        title(ui, "Activity log");
    });
    ui.horizontal(|ui| {
        if widgets::button(ui, "Copy", theme::colors().surface, 90.0, !lines.is_empty()) {
            ui.output_mut(|o| o.copied_text = lines.join("\n"));
        }
        if widgets::button(
            ui,
            "Clear log",
            theme::colors().surface,
            100.0,
            !lines.is_empty(),
        ) {
            journal::clear();
        }
    });
    egui::ScrollArea::vertical()
        .stick_to_bottom(true)
        .auto_shrink(false)
        .show(ui, |ui| {
            for line in &lines {
                let color = if line.contains("Error:") {
                    theme::colors().danger
                } else {
                    theme::colors().muted
                };
                ui.label(RichText::new(line).monospace().color(color));
            }
        });
}
