use super::{theme, widgets};
use crate::journal;
use eframe::egui::{self, RichText, Ui};

pub fn show(ui: &mut Ui) {
    let lines = journal::lines();
    ui.label(
        RichText::new("Activity log")
            .size(20.0)
            .strong()
            .color(theme::TEXT),
    );
    ui.label(RichText::new(concat!("Version ", env!("CARGO_PKG_VERSION"))).color(theme::MUTED));
    if let Some(repo) = crate::update::REPOSITORY {
        ui.hyperlink_to(
            "Download from GitHub",
            format!("https://github.com/{repo}/releases/latest"),
        );
    }
    ui.horizontal(|ui| {
        if widgets::button(ui, "Copy", theme::SURFACE, 90.0, !lines.is_empty()) {
            ui.output_mut(|o| o.copied_text = lines.join("\n"));
        }
        if widgets::button(ui, "Clear log", theme::SURFACE, 100.0, !lines.is_empty()) {
            journal::clear();
        }
    });
    egui::ScrollArea::vertical()
        .stick_to_bottom(true)
        .auto_shrink(false)
        .show(ui, |ui| {
            for line in &lines {
                let color = if line.contains("Error:") {
                    theme::DANGER
                } else {
                    theme::MUTED
                };
                ui.label(RichText::new(line).monospace().color(color));
            }
        });
}
