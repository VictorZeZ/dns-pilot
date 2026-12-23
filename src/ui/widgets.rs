use super::theme::{self, ANIM, HOVER, mix};
use eframe::egui::{self, Align2, Color32, FontId, Image, Rect, Sense, Stroke, Ui, vec2};

fn text(ui: &Ui, pos: egui::Pos2, align: Align2, value: &str, color: Color32) {
    ui.painter().text(pos, align, value, FontId::proportional(15.0), color);
}

pub fn card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    egui::Frame::none()
        .fill(theme::SURFACE)
        .rounding(theme::CARD_RADIUS)
        .inner_margin(16.0_f32)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

pub fn button(ui: &mut Ui, label: &str, fill: Color32, width: f32, enabled: bool) -> bool {
    let enabled = enabled && ui.is_enabled();
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(width, 38.0), sense);
    let ctx = ui.ctx();
    let hover = ctx.animate_bool_with_time(response.id, enabled && response.hovered(), HOVER);
    let on = ctx.animate_bool_with_time(response.id.with("on"), enabled, ANIM);
    let color = mix(mix(theme::FIELD, fill, on), Color32::WHITE, hover * 0.14);
    let shape = if response.is_pointer_button_down_on() { rect.shrink(1.5) } else { rect };
    ui.painter().rect_filled(shape, theme::RADIUS, color);
    if response.has_focus() {
        ui.painter().rect_stroke(shape, theme::RADIUS, Stroke::new(1.5_f32, theme::TEXT));
    }
    text(ui, rect.center(), Align2::CENTER_CENTER, label, mix(theme::MUTED, theme::TEXT, on));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    response.clicked()
}

pub fn icon_button(
    ui: &mut Ui,
    icon: egui::ImageSource<'_>,
    label: &str,
    hover_fill: Color32,
    angle: f32,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    let t = ui.ctx().animate_bool_with_time(response.id, response.hovered(), HOVER);
    ui.painter().rect_filled(rect, theme::RADIUS, hover_fill.gamma_multiply(t));
    Image::new(icon)
        .tint(mix(theme::MUTED, theme::TEXT, t))
        .rotate(angle, egui::Vec2::splat(0.5))
        .paint_at(ui, Rect::from_center_size(rect.center(), vec2(18.0, 18.0)));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response.on_hover_text(label).clicked()
}

/// Two options with a highlight that slides between them.
pub fn segmented(ui: &mut Ui, labels: [&str; 2], selected: usize) -> Option<usize> {
    let (rect, base) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    ui.painter().rect_filled(rect, theme::CARD_RADIUS - 2.0, theme::FIELD);
    let half = rect.width() / 2.0;
    let pos = ui.ctx().animate_value_with_time(base.id, selected as f32, ANIM);
    let part = |x: f32| {
        Rect::from_min_size(rect.min + vec2(x * half, 0.0), vec2(half, rect.height())).shrink(3.0)
    };
    ui.painter().rect_filled(part(pos), theme::RADIUS, theme::ACCENT);
    let mut clicked = None;
    for (i, label) in labels.into_iter().enumerate() {
        let r = part(i as f32);
        let response = ui.interact(r, base.id.with(i), Sense::click());
        let hovered = response.hovered() && i != selected;
        let t = ui.ctx().animate_bool_with_time(response.id, hovered, HOVER);
        ui.painter().rect_filled(r, theme::RADIUS, Color32::from_white_alpha((t * 14.0) as u8));
        text(ui, r.center(), Align2::CENTER_CENTER, label, theme::TEXT);
        if response.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// A text box with its paste button inside, at the right edge.
pub fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> (bool, bool) {
    let label = ui.label(egui::RichText::new(label).color(theme::MUTED));
    // One fixed rectangle, so the row can never stretch the card around it.
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
    ui.painter().rect_filled(rect, theme::RADIUS, theme::FIELD);
    let button = Rect::from_center_size(rect.right_center() - vec2(22.0, 0.0), vec2(36.0, 36.0));
    let text_rect = Rect::from_min_max(
        rect.min + vec2(12.0, 0.0),
        egui::pos2(button.left() - 6.0, rect.bottom()),
    );

    let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let edit = inside
        .put(
            text_rect,
            egui::TextEdit::singleline(value)
                .frame(false)
                .hint_text(hint)
                .font(egui::TextStyle::Monospace)
                .vertical_align(egui::Align::Center)
                .desired_width(text_rect.width()),
        )
        .labelled_by(label.id);
    let mut corner = inside.new_child(egui::UiBuilder::new().max_rect(button));
    let icon = egui::include_image!("../../assets/paste.svg");
    let paste = icon_button(&mut corner, icon, "Paste", theme::SURFACE, 0.0);

    let ctx = ui.ctx();
    let hover = ctx.animate_bool_with_time(edit.id.with("hover"), ui.rect_contains_pointer(rect), HOVER);
    let focus = ctx.animate_bool_with_time(edit.id.with("focus"), edit.has_focus(), ANIM);
    let color = mix(mix(theme::SURFACE, theme::MUTED, hover), theme::ACCENT, focus);
    ui.painter().rect_stroke(rect, theme::RADIUS, Stroke::new(1.0 + focus, color));
    (paste, edit.changed())
}

fn row(ui: &Ui, rect: Rect, id: egui::Id, label: &str, active: bool, current: bool) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    let t = ui.ctx().animate_bool_with_time(id, response.hovered(), HOVER);
    let base = if active { mix(theme::FIELD, theme::ACCENT, 0.35) } else { theme::FIELD };
    ui.painter().rect_filled(rect, theme::RADIUS, mix(base, theme::ACCENT, t * 0.5));
    let reserved = vec2(if current { 100.0 } else { 34.0 }, 0.0);
    let inside = ui.painter().with_clip_rect(Rect::from_min_max(rect.min, rect.max - reserved));
    if current {
        let at = rect.right_center() - vec2(36.0, 0.0);
        text(ui, at, Align2::RIGHT_CENTER, "current", theme::SUCCESS);
    }
    let pos = rect.left_center() + vec2(12.0, 0.0);
    inside.text(pos, Align2::LEFT_CENTER, label, FontId::proportional(15.0), theme::TEXT);
    response
}

/// A select box whose list slides open inside the layout.
pub fn dropdown(ui: &mut Ui, items: &[String], selected: Option<&str>, current: Option<&str>) -> Option<String> {
    let id = ui.make_persistent_id("adapter_dropdown");
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let width = ui.available_width();

    let (head, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
    let header = row(ui, head, id.with("head"), selected.unwrap_or("No active adapter"), false, selected.is_some() && selected == current);
    if header.clicked() {
        open = !open;
    }
    let t = ui.ctx().animate_bool_with_time(id.with("open"), open, ANIM);
    Image::new(egui::include_image!("../../assets/chevron.svg"))
        .tint(theme::MUTED)
        .rotate(t * std::f32::consts::PI, egui::Vec2::splat(0.5))
        .paint_at(ui, Rect::from_center_size(head.right_center() - vec2(18.0, 0.0), vec2(16.0, 16.0)));

    let mut picked = None;
    if t > 0.0 {
        let full = items.len() as f32 * 36.0;
        let (list, _) = ui.allocate_exact_size(vec2(width, full * t), Sense::hover());
        ui.scope(|ui| {
            ui.set_clip_rect(list.intersect(ui.clip_rect()));
            for (i, item) in items.iter().enumerate() {
                let min = list.min + vec2(0.0, i as f32 * 36.0);
                let rect = Rect::from_min_size(min, vec2(width, 34.0));
                let active = selected == Some(item.as_str());
                if row(ui, rect, id.with(i), item, active, current == Some(item.as_str())).clicked() {
                    picked = Some(item.clone());
                    open = false;
                }
            }
        });
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        open = false;
    }
    ui.data_mut(|d| d.insert_temp(id, open));
    picked
}
