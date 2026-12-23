use eframe::egui::{self, Color32, Rounding, Stroke};

pub const BG: Color32 = Color32::from_rgb(20, 27, 38);
pub const SURFACE: Color32 = Color32::from_rgb(31, 41, 56);
pub const FIELD: Color32 = Color32::from_rgb(13, 19, 28);
pub const ACCENT: Color32 = Color32::from_rgb(56, 121, 232);
pub const TEXT: Color32 = Color32::from_rgb(233, 238, 246);
pub const MUTED: Color32 = Color32::from_rgb(150, 164, 184);
pub const SUCCESS: Color32 = Color32::from_rgb(82, 196, 140);
pub const DANGER: Color32 = Color32::from_rgb(240, 113, 120);

pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = FIELD;
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.5, TEXT);
    let w = &mut visuals.widgets;
    for state in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        state.rounding = Rounding::same(8.0);
    }
    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 8.0);
        for font in style.text_styles.values_mut() {
            font.size *= 1.1;
        }
    });
}
