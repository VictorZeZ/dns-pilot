use super::{theme, widgets};
use crate::app::{Action, AppState, UpdateStatus};
use eframe::egui::{
    self, Align, CornerRadius, Image, Layout, Sense, Ui, ViewportCommand, include_image,
};

const PING_SIZE: egui::Vec2 = egui::vec2(66.0, 20.0);

/// Custom title bar that replaces the Windows one.
pub fn show(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let ctx = ui.ctx().clone();
    let top = CornerRadius {
        nw: theme::INNER_RADIUS,
        ne: theme::INNER_RADIUS,
        sw: 0,
        se: 0,
    };
    let frame = egui::Frame::new()
        .fill(theme::colors().surface)
        .corner_radius(top)
        .inner_margin(egui::Margin::symmetric(12, 8));
    frame.show(ui, |ui| {
        let bar =
            egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 36.0));
        // Registered first, so the window buttons on top still receive clicks.
        if ui
            .interact(bar, ui.scope_id().with("drag"), Sense::click_and_drag())
            .is_pointer_button_down_on()
            && ui.input(|i| i.pointer.primary_pressed())
        {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let offered = state.offered_version().is_some();
        ping(ui, bar, offered, state.ping_ms);
        ui.horizontal(|ui| {
            ui.set_height(36.0);
            ui.add(
                Image::new(include_image!("../../assets/logo.svg"))
                    .tint(theme::colors().accent)
                    .fit_to_exact_size(egui::vec2(22.0, 22.0)),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new("DNS Pilot")
                        .strong()
                        .color(theme::colors().text),
                )
                .selectable(false),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let close = include_image!("../../assets/close.svg");
                if widgets::icon_button(ui, close, "Close", theme::colors().danger, 0.0, true) {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                let minimize = include_image!("../../assets/minimize.svg");
                if widgets::icon_button(ui, minimize, "Minimize", theme::colors().field, 0.0, true)
                {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                update_offer(ui, state, action);
            });
        });
    });
}

/// Live ping in the middle of the title bar.
fn ping(ui: &mut Ui, bar: egui::Rect, offered: bool, ping_ms: Option<u32>) {
    // The update buttons take the middle, so make way for them.
    let shift = if offered { -48.0 } else { 0.0 };
    let area = egui::Rect::from_center_size(bar.center() + egui::vec2(shift, 0.0), PING_SIZE);
    let colors = theme::colors();
    let icon = egui::Rect::from_center_size(
        area.left_center() + egui::vec2(8.0, 0.0),
        egui::vec2(14.0, 14.0),
    );
    Image::new(include_image!("../../assets/ping.svg"))
        .tint(colors.muted)
        .paint_at(ui, icon);
    let text = ping_ms.map_or_else(|| "— ms".to_owned(), |ms| format!("{ms} ms"));
    ui.painter().text(
        area.left_center() + egui::vec2(20.0, 0.0),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::proportional(13.0),
        colors.text,
    );
    ui.interact(area, ui.scope_id().with("ping"), Sense::hover())
        .on_hover_text("Internet ping right now, through your VPN if one is on");
}

/// The two small buttons shown while a new version waits for a decision.
/// Laid out right to left, so "Skip" comes first.
fn update_offer(ui: &mut Ui, state: &AppState, action: &mut Option<Action>) {
    let Some(version) = state.offered_version() else {
        return;
    };
    let ready = matches!(state.updater.status, UpdateStatus::Ready(_));
    let (label, next, hint) = if ready {
        let hint = format!("Install version {version} and restart");
        ("Install", Action::InstallUpdate, hint)
    } else {
        let hint = format!("Download version {version}");
        ("Update", Action::DownloadUpdate, hint)
    };
    ui.add_space(4.0);
    let colors = theme::colors();
    ui.scope(|ui| {
        if widgets::compact_button(ui, "Skip", colors.field, 46.0, true) {
            *action = Some(Action::SkipUpdate);
        }
    })
    .response
    .on_hover_text("Hide until a newer version");
    ui.scope(|ui| {
        let enabled = !ready || !state.busy;
        if widgets::compact_button(ui, label, colors.accent, 64.0, enabled) {
            *action = Some(next);
        }
    })
    .response
    .on_hover_text(hint);
}
