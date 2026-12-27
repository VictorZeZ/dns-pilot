//! The tray icon's menu: a small window of our own, so it follows the theme.
use super::theme::{self, HOVER, mix};
use super::widgets::clickable;
use crate::app::{Action, AppState, TRAY_MENU_TITLE, Task, TrayMenu};
use eframe::egui::{
    self, Align2, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2, ViewportBuilder, ViewportCommand,
    ViewportId, pos2, vec2,
};

const WIDTH: f32 = 230.0;
const ROW: f32 = 32.0;
const PADDING: f32 = 6.0;
const ITEMS: usize = 5;
const PARKED: Pos2 = pos2(-10_000.0, -10_000.0);
/// Padding, the status line, a separator and the items.
const HEIGHT: f32 = 2.0 * PADDING + ROW + PADDING + ITEMS as f32 * ROW;

/// The menu window is created once and waits off screen. Creating or unhiding
/// a window on each click is slow, and Windows adds its own animation.
pub fn show(ctx: &egui::Context, state: &mut AppState, action: &mut Option<Action>) {
    if !state.tray_available {
        return;
    }
    let menu = state.tray_menu;
    // Exactly the menu: any spare room could show up as a box around it.
    let size = vec2(WIDTH, HEIGHT);
    let at = menu.map_or(PARKED, |m| position(m, size, ctx.pixels_per_point()));
    let builder = ViewportBuilder::default()
        .with_title(TRAY_MENU_TITLE)
        .with_inner_size(size)
        .with_position(at)
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_taskbar(false)
        .with_active(false)
        .with_always_on_top();
    let id = ViewportId(egui::Id::unique("tray_menu"));
    let frame = ctx.show_viewport_immediate(id, builder, |ui, _| draw(ui, menu, state));
    let mut finished = false;
    if let Some(open) = &mut state.tray_menu {
        open.focused |= frame.focused;
        open.placed = true;
        finished = frame.finished;
        if frame.dismissed || frame.chosen.is_some() {
            open.closing = true;
            ctx.request_repaint();
        }
    }
    if finished {
        state.tray_menu = None;
        // One more pass moves the window away.
        ctx.request_repaint();
    }
    // Acted on at once, while the menu is still animating out.
    if frame.chosen.is_some() {
        *action = frame.chosen;
    }
}

/// What happened in one pass of the menu window.
#[derive(Default)]
struct Pass {
    chosen: Option<Action>,
    dismissed: bool,
    focused: bool,
    /// The closing animation has ended.
    finished: bool,
}

fn draw(ui: &mut Ui, menu: Option<TrayMenu>, state: &AppState) -> Pass {
    let anim = egui::Id::unique("tray_menu_open");
    let Some(menu) = menu else {
        ui.ctx().animate_value_with_time(anim, 0.0, 0.0);
        return Pass::default();
    };
    let focused = ui.input(|i| i.viewport().focused);
    if !menu.focused && !menu.closing {
        ui.ctx().send_viewport_cmd(ViewportCommand::Focus);
    }
    let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let lost = menu.focused && focused == Some(false);

    // The window moves at the end of its first pass. Animating only after that
    // keeps the start of the movement from happening off screen.
    let t = if menu.placed {
        let target = if menu.closing { 0.0 } else { 1.0 };
        ui.ctx().animate_value_with_time(anim, target, theme::MENU)
    } else {
        ui.ctx().request_repaint();
        ui.ctx().animate_value_with_time(anim, 0.0, 0.0)
    };
    // Closing plays the same curve backwards.
    let eased = 1.0 - (1.0 - t).powi(3);
    ui.set_opacity(eased);
    let rise = vec2(0.0, (1.0 - eased) * theme::MENU_RISE);
    let chosen = items(ui, ui.max_rect().translate(rise), state);
    Pass {
        chosen: chosen.filter(|_| !menu.closing),
        dismissed: escaped || lost,
        focused: focused == Some(true),
        finished: menu.closing && t <= 0.0,
    }
}

/// Opens above and left of the cursor, kept inside the usable screen.
fn position(menu: TrayMenu, size: Vec2, scale: f32) -> Pos2 {
    let (x, y) = menu.cursor;
    let cursor = pos2(x as f32, y as f32) / scale;
    let area = menu.area.map_or(Rect::EVERYTHING, |a| {
        Rect::from_min_max(
            pos2(a.left as f32, a.top as f32) / scale,
            pos2(a.right as f32, a.bottom as f32) / scale,
        )
    });
    place(cursor, size, area)
}

fn place(cursor: Pos2, size: Vec2, area: Rect) -> Pos2 {
    let corner = cursor - size;
    pos2(
        corner.x.min(area.right() - size.x).max(area.left()),
        corner.y.min(area.bottom() - size.y).max(area.top()),
    )
}

/// The manual DNS of the selected adapter, in one line.
fn status(state: &AppState) -> String {
    let adapter = state.selected.as_deref().unwrap_or("No adapter");
    let first = state.status.v4.first().or(state.status.v6.first());
    let dns = first.map_or("Automatic DNS", String::as_str);
    format!("{adapter}: {dns}")
}

fn items(ui: &mut Ui, window: Rect, state: &AppState) -> Option<Action> {
    let colors = theme::colors();
    ui.painter()
        .rect_filled(window, theme::RADIUS, colors.surface);
    ui.painter().rect_stroke(
        window,
        theme::RADIUS,
        Stroke::new(theme::MENU_BORDER, colors.border),
        egui::StrokeKind::Inside,
    );
    let inner = window.shrink(PADDING);
    let row = |top: f32| Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), ROW));

    let head = row(inner.top());
    ui.painter().with_clip_rect(head.shrink(4.0)).text(
        head.left_center() + vec2(10.0, 0.0),
        Align2::LEFT_CENTER,
        status(state),
        FontId::proportional(12.0),
        colors.muted,
    );
    let line = head.bottom() + PADDING / 2.0;
    ui.painter()
        .hline(inner.x_range(), line, Stroke::new(1.0_f32, colors.border));

    let stop = match state.running_task() {
        Some(Task::Download) => "Cancel download",
        _ => "Stop test",
    };
    let clearable = state.status.is_custom() && !state.writing;
    let entries: [(&str, bool, Action); ITEMS] = [
        ("Open DNS Pilot", true, Action::OpenWindow),
        ("Clear DNS", clearable, Action::Clear),
        (stop, state.running_task().is_some(), Action::StopTask),
        ("Settings", true, Action::OpenSettings),
        ("Exit", true, Action::Exit),
    ];
    let mut chosen = None;
    let mut top = head.bottom() + PADDING;
    for (label, enabled, action) in entries {
        if item(ui, row(top), label, enabled) {
            chosen = Some(action);
        }
        top += ROW;
    }
    chosen
}

fn item(ui: &mut Ui, rect: Rect, label: &str, enabled: bool) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(label), sense);
    let response = clickable(response, enabled);
    let hovered = enabled && response.hovered();
    let t = ui.ctx().animate_bool_with_time(response.id, hovered, HOVER);
    let colors = theme::colors();
    let pressed = enabled && response.is_pointer_button_down_on();
    let shape = if pressed { rect.shrink(1.5) } else { rect };
    ui.painter().rect_filled(
        shape,
        theme::RADIUS,
        mix(colors.surface, colors.accent, t * 0.35),
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            shape,
            theme::RADIUS,
            Stroke::new(1.5_f32, colors.focus),
            egui::StrokeKind::Inside,
        );
    }
    let ink = if enabled {
        colors.text
    } else {
        mix(colors.surface, colors.muted, 0.55)
    };
    ui.painter().text(
        rect.left_center() + vec2(10.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        ink,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_on_screen_for_any_taskbar_side() {
        let area = Rect::from_min_max(pos2(0.0, 40.0), pos2(1920.0, 1080.0));
        let size = vec2(200.0, 100.0);
        assert_eq!(place(pos2(1800.0, 1100.0), size, area), pos2(1600.0, 980.0));
        assert_eq!(place(pos2(50.0, 10.0), size, area), pos2(0.0, 40.0));
    }
}
