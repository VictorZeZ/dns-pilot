use eframe::egui::{self, Color32, Stroke};

pub const BG: Color32 = Color32::from_rgb(20, 27, 38);
pub const SURFACE: Color32 = Color32::from_rgb(31, 41, 56);
pub const FIELD: Color32 = Color32::from_rgb(13, 19, 28);
pub const ACCENT: Color32 = Color32::from_rgb(56, 121, 232);
pub const TEXT: Color32 = Color32::from_rgb(233, 238, 246);
pub const MUTED: Color32 = Color32::from_rgb(150, 164, 184);
pub const SUCCESS: Color32 = Color32::from_rgb(82, 196, 140);
pub const DANGER: Color32 = Color32::from_rgb(215, 82, 94);

/// Transition durations in seconds: hover feels instant, movement stays visible.
pub const RADIUS: f32 = 10.0;
pub const CARD_RADIUS: f32 = 14.0;
pub const HOVER: f32 = 0.06;
pub const ANIM: f32 = 0.12;
pub const PAGE: f32 = 0.2;
pub const WARNING: Color32 = Color32::from_rgb(226, 170, 82);
pub const FOCUS: Color32 = Color32::from_rgb(130, 170, 240);
pub const BORDER: Color32 = Color32::from_rgb(58, 72, 94);

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.5_f32, TEXT);
    // Tooltips, scrollbars and text selection follow the same corners.
    let w = &mut visuals.widgets;
    for state in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        state.rounding = egui::Rounding::same(RADIUS);
    }
    visuals.window_rounding = egui::Rounding::same(RADIUS);
    visuals.menu_rounding = egui::Rounding::same(RADIUS);
    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        for font in style.text_styles.values_mut() {
            font.size *= 1.1;
        }
    });
}
