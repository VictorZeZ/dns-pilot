//! Full pages that slide horizontally inside an area.
use super::theme;
use eframe::egui::{self, Rect, Ui, vec2};

/// Margin around a page's content.
pub const PADDING: f32 = 18.0;

pub fn show(
    ui: &mut Ui,
    area: Rect,
    id: &str,
    current: usize,
    mut page: impl FnMut(&mut Ui, usize),
) {
    let pos = ui
        .ctx()
        .animate_value_with_time(ui.scope_id().with(id), current as f32, theme::PAGE);
    // Both neighbours are partly visible while moving.
    for index in [pos.floor() as usize, pos.ceil() as usize] {
        let x = (index as f32 - pos) * area.width();
        let rect = area.shrink(PADDING).translate(vec2(x, 0.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.set_clip_rect(area.intersect(ui.clip_rect()));
        child.push_id((id, index), |ui| page(ui, index));
        if pos.fract() == 0.0 {
            break;
        }
    }
}
