//! A dialog that rises over the window. Callers supply only its content.
use super::{theme, widgets};
use eframe::egui::{self, Align2, RichText, Ui, vec2};

const WIDTH: f32 = 300.0;

#[derive(Clone, Copy)]
pub enum Style {
    Primary,
    Neutral,
    Danger,
}

pub struct Modal<'a> {
    /// Tells dialogs apart, so that each one animates on its own.
    pub id: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    /// Stacked from top to bottom.
    pub buttons: &'a [(&'a str, Style)],
    /// An optional on/off row above the buttons.
    pub option: Option<(&'a str, &'a mut bool)>,
    pub footnote: Option<&'a str>,
    /// A button that leads to another dialog, so the dimming stays.
    pub followed_by: Option<usize>,
}

#[derive(Clone, Copy)]
pub enum Reply {
    /// Index into `buttons`.
    Button(usize),
    /// Escape or a click outside.
    Dismissed,
}

/// Call last, so the dimming covers everything already drawn. The reply is
/// returned once the dialog has slid away.
pub fn show(ui: &mut Ui, modal: Modal<'_>) -> Option<Reply> {
    let ctx = ui.ctx().clone();
    let id = egui::Id::unique(("modal", modal.id));
    let scrim_id = egui::Id::unique("modal_scrim");
    let (opened, leaving_id) = (id.with("opened"), id.with("leaving"));
    let leaving = ctx.data(|d| d.get_temp::<Reply>(leaving_id));
    // egui starts an animation at its target unless it is given a start value.
    if ctx.data(|d| d.get_temp::<bool>(opened)).is_none() {
        ctx.animate_value_with_time(id, 0.0, 0.0);
        ctx.data_mut(|d| d.insert_temp(opened, true));
    }
    if ctx.data(|d| d.get_temp::<bool>(scrim_id)).is_none() {
        ctx.animate_value_with_time(scrim_id.with("level"), 0.0, 0.0);
        ctx.data_mut(|d| d.insert_temp(scrim_id, true));
    }

    let target = if leaving.is_some() { 0.0 } else { 1.0 };
    let t = ctx.animate_value_with_time(id, target, theme::PAGE);
    let handing_over = matches!(leaving, Some(Reply::Button(i)) if modal.followed_by == Some(i));
    let dim = if handing_over { 1.0 } else { target };
    let dim = ctx.animate_value_with_time(scrim_id.with("level"), dim, theme::PAGE);

    let window = ui.max_rect();
    let scrim = theme::SCRIM.gamma_multiply(dim * dim * (3.0 - 2.0 * dim));
    ui.painter()
        .rect_filled(window, theme::WINDOW_RADIUS, scrim);

    // Ease out on the way up; played backwards it speeds up on the way down.
    let hidden = (1.0 - t).powi(3);
    let area = egui::Modal::default_area(id)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, hidden * window.height()))
        .constrain(false)
        .fade_in(false);
    let response = egui::Modal::new(id)
        .area(area)
        // Dimmed above instead, so the shadow margin stays clear.
        .backdrop_color(egui::Color32::TRANSPARENT)
        .frame(egui::Frame::NONE)
        .show(&ctx, |ui| card(ui, window, modal));
    let dismissed = response.should_close();

    let Some(reply) = leaving else {
        let reply = response
            .inner
            .map(Reply::Button)
            .or_else(|| dismissed.then_some(Reply::Dismissed));
        if let Some(reply) = reply {
            ctx.data_mut(|d| d.insert_temp(leaving_id, reply));
            ctx.request_repaint();
        }
        return None;
    };
    if t > 0.0 {
        return None;
    }
    ctx.data_mut(|d| {
        d.remove::<Reply>(leaving_id);
        d.remove::<bool>(opened);
    });
    Some(reply)
}

/// Clipped to the window, so it slides in from the window's edge.
fn card(ui: &mut Ui, window: egui::Rect, modal: Modal<'_>) -> Option<usize> {
    let colors = theme::colors();
    ui.set_clip_rect(window.intersect(ui.clip_rect()));
    egui::Frame::new()
        .fill(colors.surface)
        .stroke(egui::Stroke::new(1.0_f32, colors.border))
        .corner_radius(theme::CARD_RADIUS)
        .inner_margin(18.0_f32)
        .show(ui, |ui| content(ui, modal))
        .inner
}

fn content(ui: &mut Ui, modal: Modal<'_>) -> Option<usize> {
    let colors = theme::colors();
    ui.set_width(WIDTH);
    let title = RichText::new(modal.title).size(18.0).strong();
    ui.label(title.color(colors.text));
    ui.label(RichText::new(modal.body).color(colors.muted));
    if let Some((label, value)) = modal.option
        && widgets::switch(ui, label, *value)
    {
        *value = !*value;
    }
    let mut clicked = None;
    for (i, (label, style)) in modal.buttons.iter().enumerate() {
        let fill = match style {
            Style::Primary => colors.accent,
            Style::Neutral => colors.field,
            Style::Danger => colors.danger,
        };
        if widgets::button(ui, label, fill, WIDTH, true) {
            clicked = Some(i);
        }
    }
    if let Some(note) = modal.footnote {
        ui.label(RichText::new(note).small().color(colors.muted));
    }
    clicked
}
