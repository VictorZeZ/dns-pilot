use super::{
    dns_page, finder_page, header, nav, pager, prompts, scanner_page, settings_page, theme,
    tray_menu, window,
};
use crate::app::{Action, AppState, Page};
use eframe::egui;

/// Draws the window and returns what the user asked for, if anything.
pub fn show(ui: &mut egui::Ui, state: &mut AppState) -> Option<Action> {
    theme::sync(ui.ctx(), state.settings.theme);
    window::fit(ui.ctx());
    let mut action = None;
    theme::paint_window_shadow(ui.painter(), ui.max_rect() - theme::SHADOW_MARGIN);
    let window = egui::Frame::new()
        .fill(theme::colors().bg)
        .corner_radius(theme::WINDOW_RADIUS)
        .stroke(egui::Stroke::new(1.0_f32, theme::colors().border))
        .outer_margin(theme::SHADOW_MARGIN)
        .inner_margin(1.0_f32);
    egui::CentralPanel::default().frame(window).show(ui, |ui| {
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
                Page::Finder => finder_page::show(ui, state, &mut action),
                Page::Settings => settings_page::show(ui, state, &mut action),
            },
        );
        prompts::show(ui, state, &mut action);
    });
    tray_menu::show(ui.ctx(), state, &mut action);
    action
}
