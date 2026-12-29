//! The section bar docked to the bottom of the window.
use super::theme::{self, ANIM, HOVER, mix};
use super::widgets::clickable;
use crate::app::{AppState, Page};
use eframe::egui::{
    self, Align2, CornerRadius, FontId, Image, Rect, Sense, Stroke, Ui, include_image, vec2,
};

pub const HEIGHT: f32 = 58.0;

pub fn show(ui: &mut Ui, bar: Rect, state: &mut AppState) {
    let bottom = CornerRadius {
        nw: 0,
        ne: 0,
        sw: theme::INNER_RADIUS,
        se: theme::INNER_RADIUS,
    };
    ui.painter()
        .rect_filled(bar, bottom, theme::colors().surface);
    let width = bar.width() / Page::ALL.len() as f32;
    let index = Page::ALL.iter().position(|p| *p == state.page).unwrap_or(0);
    let pos =
        ui.ctx()
            .animate_value_with_time(ui.scope_id().with("nav"), index as f32, theme::PAGE);
    let part = |x: f32| {
        Rect::from_min_size(bar.min + vec2(x * width, 0.0), vec2(width, HEIGHT))
            .shrink2(vec2(14.0, 6.0))
    };
    let highlight = mix(theme::colors().surface, theme::colors().accent, 0.25);
    ui.painter()
        .rect_filled(part(pos), theme::RADIUS, highlight);

    for (i, page) in Page::ALL.into_iter().enumerate() {
        let (icon, label) = match page {
            Page::Dns => (include_image!("../../assets/dns.svg"), "DNS"),
            Page::Scanner => (include_image!("../../assets/scan.svg"), "Scanner"),
            Page::Finder => (include_image!("../../assets/finder.svg"), "Finder"),
            Page::Settings => (include_image!("../../assets/settings.svg"), "Settings"),
        };
        let rect = part(i as f32);
        // The open tab has nowhere to go, so it takes no hover or clicks.
        let open = state.page == page;
        let sense = if open { Sense::hover() } else { Sense::click() };
        let response = ui.interact(rect, ui.scope_id().with(("nav", i)), sense);
        let response = clickable(response, !open);
        let hovered = !open && response.hovered();
        let hover = ui.ctx().animate_bool_with_time(response.id, hovered, HOVER);
        let active =
            ui.ctx()
                .animate_bool_with_time(response.id.with("on"), state.page == page, ANIM);
        let pressed = !open && response.is_pointer_button_down_on();
        let shade = if pressed { 28.0 } else { hover * 12.0 };
        ui.painter()
            .rect_filled(rect, theme::RADIUS, theme::shade(shade));
        if response.has_focus() {
            let stroke = Stroke::new(1.5_f32, theme::colors().focus);
            ui.painter()
                .rect_stroke(rect, theme::RADIUS, stroke, egui::StrokeKind::Middle);
        }
        let color = mix(
            theme::colors().muted,
            theme::colors().text,
            active.max(hover),
        );
        let at = rect.center() - vec2(0.0, 8.0);
        Image::new(icon)
            .tint(color)
            .paint_at(ui, Rect::from_center_size(at, vec2(18.0, 18.0)));
        let below = rect.center() + vec2(0.0, 13.0);
        let font = FontId::proportional(12.0);
        ui.painter()
            .text(below, Align2::CENTER_CENTER, label, font, color);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        if response.clicked() {
            state.page = page;
            state.showing_log = false;
            // Messages belong to the page where the action happened.
            state.notice = None;
        }
    }
}
