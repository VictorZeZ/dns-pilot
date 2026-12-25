use super::{dns_page, header, nav, pager, scanner_page, settings_page, theme};
use crate::app::{Action, AppState, Page};
use eframe::egui;

/// Draws the window and returns what the user asked for, if anything.
pub fn show(ctx: &egui::Context, state: &mut AppState) -> Option<Action> {
    theme::sync(ctx);
    let mut action = None;
    let window = egui::Frame::none()
        .fill(theme::colors().bg)
        .rounding(14.0_f32)
        .stroke(egui::Stroke::new(1.0_f32, theme::colors().border))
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
        let mut body = ui.available_rect_before_wrap();
        ui.allocate_rect(body, egui::Sense::hover());
        body.max.y -= nav::HEIGHT;
        let bar =
            egui::Rect::from_min_size(body.left_bottom(), egui::vec2(body.width(), nav::HEIGHT));
        nav::show(ui, bar, state);
        let index = Page::ALL.iter().position(|p| *p == state.page);
        pager::show(
            ui,
            body,
            "pages",
            index.unwrap_or(0),
            |ui, i| match Page::ALL[i] {
                Page::Dns => dns_page::show(ui, state, &mut action),
                Page::Scanner => scanner_page::show(ui, state, &mut action),
                Page::Settings => settings_page::show(ui, state, &mut action),
            },
        );
    });
    action
}
