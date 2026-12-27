use crate::domain::ThemeChoice;
use eframe::egui::{self, Color32, Stroke, Theme, ThemePreference};
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Palette {
    pub bg: Color32,
    pub surface: Color32,
    pub field: Color32,
    pub accent: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub success: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub focus: Color32,
    pub border: Color32,
    /// What hovered and pressed surfaces are blended towards.
    pub highlight: Color32,
}

const DARK: Palette = Palette {
    bg: Color32::from_rgb(20, 27, 38),
    surface: Color32::from_rgb(31, 41, 56),
    field: Color32::from_rgb(13, 19, 28),
    accent: Color32::from_rgb(56, 121, 232),
    text: Color32::from_rgb(233, 238, 246),
    muted: Color32::from_rgb(150, 164, 184),
    success: Color32::from_rgb(82, 196, 140),
    danger: Color32::from_rgb(215, 82, 94),
    warning: Color32::from_rgb(226, 170, 82),
    focus: Color32::from_rgb(130, 170, 240),
    border: Color32::from_rgb(58, 72, 94),
    highlight: Color32::WHITE,
};

const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(238, 242, 248),
    surface: Color32::from_rgb(255, 255, 255),
    field: Color32::from_rgb(224, 231, 241),
    accent: Color32::from_rgb(43, 104, 214),
    text: Color32::from_rgb(24, 33, 47),
    muted: Color32::from_rgb(82, 96, 117),
    success: Color32::from_rgb(20, 122, 78),
    danger: Color32::from_rgb(188, 45, 60),
    warning: Color32::from_rgb(145, 94, 8),
    focus: Color32::from_rgb(20, 78, 185),
    border: Color32::from_rgb(194, 204, 220),
    highlight: Color32::BLACK,
};

/// Follows the theme in effect; refreshed by `sync` at the start of each frame.
static IS_DARK: AtomicBool = AtomicBool::new(true);

pub fn colors() -> &'static Palette {
    if IS_DARK.load(Ordering::Relaxed) {
        &DARK
    } else {
        &LIGHT
    }
}

pub fn sync(ctx: &egui::Context, choice: ThemeChoice) {
    ctx.set_theme(preference(choice));
    IS_DARK.store(ctx.theme() == Theme::Dark, Ordering::Relaxed);
}

fn preference(choice: ThemeChoice) -> ThemePreference {
    match choice {
        ThemeChoice::System => ThemePreference::System,
        ThemeChoice::Light => ThemePreference::Light,
        ThemeChoice::Dark => ThemePreference::Dark,
    }
}

/// Text that stays readable on a button or highlight of this colour.
pub fn on(fill: Color32) -> Color32 {
    let p = colors();
    if fill == p.accent || fill == p.danger {
        Color32::WHITE
    } else {
        p.text
    }
}

/// A translucent hover or press layer.
pub fn shade(alpha: f32) -> Color32 {
    let base = colors().highlight;
    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha as u8)
}

/// Transition durations in seconds: hover feels instant, movement stays visible.
/// Transparent room around the window for its shadow, which falls mostly below.
pub const SHADOW_MARGIN: egui::Margin = egui::Margin {
    left: 16,
    right: 16,
    top: 12,
    bottom: 32,
};
pub const WINDOW_RADIUS: f32 = 14.0;
/// Corners of the bars inside the window border.
pub const INNER_RADIUS: u8 = 13;
/// The handle of a switch, white in both themes.
pub const KNOB: Color32 = Color32::WHITE;

/// Tailwind's `shadow-xl`: (drop, blur, inset) per layer, each 10% black. The
/// inset stands in for CSS's negative spread, which egui does not have.
const SHADOW_LAYERS: [(i8, u8, f32); 2] = [(20, 25, 5.0), (8, 10, 6.0)];

pub fn paint_window_shadow(painter: &egui::Painter, window: egui::Rect) {
    for (drop, blur, inset) in SHADOW_LAYERS {
        let shadow = egui::Shadow {
            offset: [0, drop],
            blur,
            spread: 0,
            color: Color32::from_black_alpha(26),
        };
        painter.add(shadow.as_shape(window.shrink(inset), WINDOW_RADIUS));
    }
}

/// Dims the window behind a modal.
pub const SCRIM: Color32 = Color32::from_black_alpha(150);
pub const RADIUS: f32 = 10.0;
pub const CARD_RADIUS: f32 = 14.0;
pub const HOVER: f32 = 0.06;
pub const ANIM: f32 = 0.12;
pub const PAGE: f32 = 0.2;
/// A menu appearing under the cursor has to feel immediate.
pub const MENU: f32 = 0.15;
/// How far the menu rises while appearing.
pub const MENU_RISE: f32 = 14.0;
pub const MENU_BORDER: f32 = 1.5;

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn visuals(theme: Theme, p: &Palette) -> egui::Visuals {
    let mut visuals = theme.default_visuals();
    visuals.panel_fill = p.bg;
    visuals.hyperlink_color = p.accent;
    visuals.selection.bg_fill = p.accent.gamma_multiply(0.45);
    visuals.selection.stroke = Stroke::new(1.5_f32, p.text);
    // Tooltips, scrollbars and text selection follow the same corners.
    let w = &mut visuals.widgets;
    for state in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        state.corner_radius = egui::CornerRadius::from(RADIUS);
    }
    visuals.window_corner_radius = egui::CornerRadius::from(RADIUS);
    visuals.menu_corner_radius = egui::CornerRadius::from(RADIUS);
    visuals
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_visuals_of(Theme::Dark, visuals(Theme::Dark, &DARK));
    ctx.set_visuals_of(Theme::Light, visuals(Theme::Light, &LIGHT));
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        for font in style.text_styles.values_mut() {
            font.size *= 1.1;
        }
    });
}
