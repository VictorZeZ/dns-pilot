//! Window size, lowered on screens too short for the full height.
use super::theme::SHADOW_MARGIN;
use eframe::egui::{self, Pos2, Vec2, ViewportCommand, pos2, vec2};

const WIDTH: f32 = 420.0;
const HEIGHT: f32 = 676.0;
/// Room left for the taskbar, which the monitor size includes.
const TASKBAR: f32 = 48.0;

/// The window including the transparent room for its shadow.
pub fn size() -> Vec2 {
    vec2(WIDTH, HEIGHT) + SHADOW_MARGIN.sum()
}

/// Runs once, as soon as the screen size is known.
pub fn fit(ctx: &egui::Context) {
    let done = egui::Id::unique("window_fitted");
    if ctx.data(|d| d.get_temp::<bool>(done)).is_some() {
        return;
    }
    let (monitor, outer) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().outer_rect));
    let (Some(monitor), Some(outer)) = (monitor, outer) else {
        return;
    };
    ctx.data_mut(|d| d.insert_temp(done, true));
    if let Some((size, position)) = fitted(monitor, outer.min) {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(position));
    }
}

/// New size and position, or None when the full window already fits.
fn fitted(monitor: Vec2, origin: Pos2) -> Option<(Vec2, Pos2)> {
    let full = size();
    let height = monitor.y - TASKBAR;
    (height < full.y).then(|| {
        // Centred in the space above the taskbar.
        let y = origin.y + (full.y - height) / 2.0 - TASKBAR / 2.0;
        (vec2(full.x, height), pos2(origin.x, y))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinks_only_on_short_screens() {
        assert!(fitted(vec2(1920.0, 1080.0), Pos2::ZERO).is_none());
        let (size, _) = fitted(vec2(1280.0, 720.0), Pos2::ZERO).unwrap();
        assert_eq!(size.y, 672.0);
    }
}
