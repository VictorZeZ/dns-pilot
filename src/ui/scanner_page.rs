//! Test controls, the ranked provider list and "Set selected".
use super::dns_page::{feedback, muted};
use super::theme::{self, ANIM, HOVER, mix};
use super::widgets::{self, Segment};
use super::{add_page, pager};
use crate::app::{Action, AppState, ScannerState};
use crate::domain::{Depth, FamilyChoice, Provider, Stats};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Rect, RichText, Sense, Ui, pos2, vec2,
};

const ROW: f32 = 48.0;
const DETAIL: f32 = 20.0;
const GAP: f32 = 6.0;
const FAST_MS: f32 = 60.0;
const SLOW_MS: f32 = 150.0;

pub fn show(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    // The add form slides in over the list, inside this page.
    let area = ui.max_rect().expand(pager::PADDING);
    let index = usize::from(state.scanner.adding);
    pager::show(ui, area, "scanner", index, |ui, i| {
        if i == 0 {
            list_page(ui, state, action);
        } else {
            add_page::show(ui, state, action);
        }
    });
}

fn list_page(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    controls(ui, &mut state.scanner, action);
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        apply_bar(ui, state, action);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| list(ui, state, action));
        });
    });
}

fn controls(ui: &mut Ui, scanner: &mut ScannerState, action: &mut Option<Action>) {
    let running = scanner.scan.is_some();
    let count = scanner.targets().len();
    let segments = Depth::ALL.map(|d| Segment {
        hint: Some(d.estimate(count)),
        ..Segment::new(d.label())
    });
    let selected = Depth::ALL.iter().position(|d| *d == scanner.depth);
    ui.add_enabled_ui(!running, |ui| {
        if let Some(i) = widgets::segmented(ui, &segments, selected.unwrap_or(0)) {
            scanner.depth = Depth::ALL[i];
        }
    });
    ui.horizontal(|ui| {
        let add_width = 90.0;
        let width = ui.available_width() - add_width - ui.spacing().item_spacing.x;
        let (label, fill, next) = if running {
            ("Stop test", theme::DANGER, Action::StopScan)
        } else {
            ("Start test", theme::ACCENT, Action::StartScan)
        };
        if widgets::button(ui, label, fill, width, count > 0) {
            *action = Some(next);
        }
        if widgets::button(ui, "Add", theme::SURFACE, add_width, !running) {
            scanner.adding = true;
            scanner.form.error = None;
        }
    });
    progress(ui, scanner);
}

fn progress(ui: &mut Ui, scanner: &ScannerState) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
    let done = scanner.results.len() as f32 / scanner.total.max(1) as f32;
    let id = ui.id().with("progress");
    let shown = ui.ctx().animate_value_with_time(id, done, theme::PAGE);
    let visible = ui
        .ctx()
        .animate_bool_with_time(id.with("on"), scanner.scan.is_some(), ANIM);
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, theme::FIELD.gamma_multiply(visible));
    let filled = Rect::from_min_size(rect.min, vec2(rect.width() * shown, rect.height()));
    painter.rect_filled(filled, 2.0, theme::ACCENT.gamma_multiply(visible));
}

/// Drawn bottom-up: the first item here is the lowest on screen.
fn apply_bar(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let scanner = &state.scanner;
    let selected = scanner.selected();
    let is_best = scanner
        .best()
        .zip(selected)
        .is_some_and(|(best, chosen)| best.name == chosen.name);
    let ready = scanner.finished()
        && selected.is_some()
        && !scanner.selected_configs().is_empty()
        && state.selected.is_some()
        && !state.busy;
    // A fixed height: in a bottom-up layout a growing row would slide under the bar.
    let row = vec2(ui.available_width(), 38.0);
    ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
        let t = ui
            .ctx()
            .animate_bool_with_time(ui.id().with("best"), is_best, ANIM);
        let width = ui.available_width() - t * 64.0;
        if widgets::button(ui, "Set selected", theme::ACCENT, width, ready) {
            *action = Some(Action::ApplySelected);
        }
        if t > 0.0 {
            let color = theme::SUCCESS.gamma_multiply(t);
            ui.label(RichText::new("(Best)").color(color));
        }
    });

    let effective = selected.and_then(|p| p.effective(scanner.choice));
    let segments = FamilyChoice::ALL.map(|c| Segment {
        enabled: selected.is_none_or(|p| p.supports(c)),
        ..Segment::new(c.label())
    });
    let shown = effective.unwrap_or(scanner.choice);
    let index = FamilyChoice::ALL.iter().position(|c| *c == shown);
    if let Some(i) = widgets::segmented(ui, &segments, index.unwrap_or(0)) {
        state.scanner.set_choice(FamilyChoice::ALL[i]);
    }
    match &state.selected {
        Some(adapter) => muted(ui, &format!("Set on: {adapter}")),
        None => muted(ui, "No active adapter."),
    }
    feedback(ui, state);
    if let Some(error) = &state.scanner.store_error {
        ui.label(RichText::new(error).color(theme::DANGER));
    }
}

fn list(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let scanner = &mut state.scanner;
    let ctx = ui.ctx().clone();
    let order = scanner.ranked();
    let extras: Vec<f32> = order
        .iter()
        .map(|&i| {
            let p = &scanner.providers[i];
            let open = scanner.selected.as_ref() == Some(&p.name);
            let id = egui::Id::new(("open", &p.name));
            let t = ctx.animate_bool_with_time(id, open, ANIM);
            t * details_height(p)
        })
        .collect();
    let total = order.len() as f32 * (ROW + GAP) + extras.iter().sum::<f32>();
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), total), Sense::hover());
    let mut above = 0.0;
    for (rank, (&i, extra)) in order.iter().zip(extras).enumerate() {
        let provider = scanner.providers[i].clone();
        // Only the rank is animated, so rows glide to their place after a test.
        let slot = egui::Id::new(("rank", &provider.name));
        let y = ctx.animate_value_with_time(slot, rank as f32 * (ROW + GAP), theme::PAGE) + above;
        above += extra;
        let rect = Rect::from_min_size(area.min + vec2(0.0, y), vec2(area.width(), ROW + extra));
        if ui.is_rect_visible(rect) {
            row(ui, rect, &provider, scanner, action);
        }
    }
}

fn details_height(provider: &Provider) -> f32 {
    let lines = provider.ipv4.len() + provider.ipv6.len();
    let remove = if !provider.builtin { 30.0 } else { 0.0 };
    lines as f32 * DETAIL + remove + GAP
}

/// Ping and loss text with the colour that rates them.
fn rating(stats: &Stats) -> (String, Color32) {
    if stats.received == 0 {
        return ("No response".to_owned(), theme::DANGER);
    }
    let color = match stats.average_ms {
        ms if ms < FAST_MS && stats.received == stats.sent => theme::SUCCESS,
        ms if ms < SLOW_MS => theme::WARNING,
        _ => theme::DANGER,
    };
    let text = format!(
        "{:.0} ms, {:.0}% loss",
        stats.average_ms,
        stats.loss_percent()
    );
    (text, color)
}

/// The row summary over every address of the chosen family.
fn summary(provider: &Provider, scanner: &ScannerState) -> (String, Color32) {
    if !provider.supports(scanner.choice) {
        let missing = format!("No {}", scanner.choice.label());
        let text = if scanner.choice == FamilyChoice::Both {
            "One family only".to_owned()
        } else {
            missing
        };
        return (text, theme::MUTED);
    }
    let found: Vec<&Stats> = provider
        .addresses(scanner.choice)
        .filter_map(|ip| scanner.results.get(&ip))
        .collect();
    if found.is_empty() {
        let waiting = if scanner.scan.is_some() {
            "Testing…"
        } else {
            "Not tested"
        };
        return (waiting.to_owned(), theme::MUTED);
    }
    let sent = found.iter().map(|s| s.sent).sum();
    let received: u32 = found.iter().map(|s| s.received).sum();
    let time: f32 = found.iter().map(|s| s.average_ms * s.received as f32).sum();
    rating(&Stats {
        sent,
        received,
        average_ms: time / received.max(1) as f32,
        jitter_ms: 0.0,
    })
}

fn row(
    ui: &mut Ui,
    rect: Rect,
    provider: &Provider,
    scanner: &mut ScannerState,
    action: &mut Option<Action>,
) {
    let id = egui::Id::new(("row", &provider.name));
    let head = Rect::from_min_size(rect.min, vec2(rect.width(), ROW));
    let response = ui.interact(head, id, Sense::click());
    let selected = scanner.selected.as_ref() == Some(&provider.name);
    let hover = ui
        .ctx()
        .animate_bool_with_time(id, response.hovered(), HOVER);
    let on = ui
        .ctx()
        .animate_bool_with_time(id.with("on"), selected, ANIM);
    let pressed = if response.is_pointer_button_down_on() {
        0.1
    } else {
        0.0
    };
    let base = mix(theme::SURFACE, theme::ACCENT, on * 0.28);
    let fill = mix(base, Color32::WHITE, hover * 0.06 + pressed);
    ui.painter().rect_filled(rect, theme::RADIUS, fill);
    let border = if response.has_focus() {
        theme::TEXT
    } else {
        theme::ACCENT.gamma_multiply(on)
    };
    ui.painter()
        .rect_stroke(rect, theme::RADIUS, egui::Stroke::new(1.0_f32, border));

    let (text, color) = summary(provider, scanner);
    let right = head.right_center() - vec2(12.0, 0.0);
    let small = FontId::proportional(13.0);
    let used = ui
        .painter()
        .text(right, Align2::RIGHT_CENTER, text, small, color);
    let clip = Rect::from_min_max(head.min, pos2(used.left() - 8.0, head.bottom()));
    let mut name = provider.name.clone();
    if !provider.builtin {
        name.push_str("  (yours)");
    }
    ui.painter()
        .with_clip_rect(clip.intersect(ui.clip_rect()))
        .text(
            head.left_center() + vec2(12.0, 0.0),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(15.0),
            theme::TEXT,
        );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::SelectableLabel, true, &provider.name)
    });
    if response.clicked() {
        scanner.selected = Some(provider.name.clone());
        scanner.confirm_remove = None;
    }
    if rect.height() > ROW {
        details(ui, rect, provider, scanner, action);
    }
}

/// Each address with its own result, revealed under the selected row.
fn details(
    ui: &mut Ui,
    rect: Rect,
    provider: &Provider,
    scanner: &mut ScannerState,
    action: &mut Option<Action>,
) {
    let clip = rect.intersect(ui.clip_rect());
    let painter = ui.painter().with_clip_rect(clip);
    let mut y = rect.top() + ROW + DETAIL / 2.0;
    for address in provider.ipv4.iter().chain(&provider.ipv6) {
        let font = FontId::monospace(12.0);
        let at = pos2(rect.left() + 12.0, y);
        painter.text(at, Align2::LEFT_CENTER, address, font, theme::MUTED);
        let stats = address.parse().ok().and_then(|ip| scanner.results.get(&ip));
        if let Some((text, color)) = stats.map(rating) {
            let at = pos2(rect.right() - 12.0, y);
            let font = FontId::proportional(12.0);
            painter.text(at, Align2::RIGHT_CENTER, text, font, color);
        }
        y += DETAIL;
    }
    let open = scanner.selected.as_ref() == Some(&provider.name);
    if provider.builtin || !open {
        return;
    }
    let button = Rect::from_min_size(pos2(rect.left() + 12.0, y - 6.0), vec2(150.0, 30.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(button));
    child.set_clip_rect(clip);
    let confirming = scanner.confirm_remove.as_ref() == Some(&provider.name);
    let label = if confirming {
        "Confirm remove"
    } else {
        "Remove"
    };
    let fill = if confirming {
        theme::DANGER
    } else {
        theme::FIELD
    };
    let idle = scanner.scan.is_none();
    if widgets::compact_button(&mut child, label, fill, 150.0, idle) {
        if confirming {
            *action = Some(Action::RemoveProvider(provider.name.clone()));
        } else {
            scanner.confirm_remove = Some(provider.name.clone());
        }
    }
}
