//! Test controls, the ranked provider list and "Set selected".
use super::dns_page::{feedback, muted};
use super::theme::{self, ANIM, HOVER, mix};
use super::widgets::{self, Segment};
use super::{add_page, pager};
use crate::app::{Action, AppState, ScannerState};
use crate::domain::{Depth, FamilyChoice, Grade, Kind, Link, Provider, Quality};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Rect, RichText, Sense, Ui, pos2, vec2,
};

const ROW: f32 = 48.0;
const DETAIL: f32 = 20.0;
const GAP: f32 = 6.0;
const DOT_RADIUS: f32 = 4.0;
const BEST_WIDTH: f32 = 70.0;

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
    controls(ui, &mut state.scanner, state.finder.running(), action);
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        apply_bar(ui, state, action);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            family_lists(ui, state, action);
        });
    });
}

/// One list per family choice, sliding sideways like the app's pages.
fn family_lists(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());
    let shown = state.scanner.choice;
    let index = FamilyChoice::ALL.iter().position(|c| *c == shown);
    let outer = area.expand(pager::PADDING);
    pager::show(ui, outer, "families", index.unwrap_or(0), |ui, i| {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                list(ui, &mut state.scanner, FamilyChoice::ALL[i], action);
            });
    });
}

fn controls(ui: &mut Ui, scanner: &mut ScannerState, searching: bool, action: &mut Option<Action>) {
    let running = scanner.scan.is_some();
    let count = scanner.targets().len();
    let segments = Depth::ALL.map(|d| Segment {
        hint: Some(d.estimate(count)),
        locked: d == scanner.depth,
        ..Segment::new(d.label())
    });
    let selected = Depth::ALL.iter().position(|d| *d == scanner.depth);
    ui.add_enabled_ui(!running, |ui| {
        if let Some(i) = widgets::segmented(ui, &segments, selected.unwrap_or(0)) {
            scanner.depth = Depth::ALL[i];
        }
    });
    ui.horizontal(|ui| {
        let (clear_width, add_width) = (72.0, 64.0);
        let spacing = 2.0 * ui.spacing().item_spacing.x;
        let width = ui.available_width() - clear_width - add_width - spacing;
        let (label, fill, next) = if running {
            ("Stop test", theme::colors().danger, Action::StopScan)
        } else if scanner.tested() {
            ("Test again", theme::colors().accent, Action::StartScan)
        } else {
            ("Start test", theme::colors().accent, Action::StartScan)
        };
        // A search running alongside would distort both measurements.
        if widgets::button(ui, label, fill, width, count > 0 && !searching) {
            *action = Some(next);
        }
        let clearable = !running && scanner.tested();
        if widgets::button(ui, "Clear", theme::colors().surface, clear_width, clearable) {
            scanner.clear_results();
        }
        if widgets::button(ui, "Add", theme::colors().surface, add_width, !running) {
            scanner.adding = true;
            scanner.form.error = None;
        }
    });
    progress(ui, scanner);
}

fn progress(ui: &mut Ui, scanner: &ScannerState) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
    let done = scanner.results.len() as f32 / scanner.total.max(1) as f32;
    let id = ui.scope_id().with("progress");
    let shown = ui.ctx().animate_value_with_time(id, done, theme::PAGE);
    let visible = ui
        .ctx()
        .animate_bool_with_time(id.with("on"), scanner.scan.is_some(), ANIM);
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        rect.height() / 2.0,
        theme::colors().field.gamma_multiply(visible),
    );
    let filled = Rect::from_min_size(rect.min, vec2(rect.width() * shown, rect.height()));
    painter.rect_filled(
        filled,
        rect.height() / 2.0,
        theme::colors().accent.gamma_multiply(visible),
    );
}

/// Drawn bottom-up: the first item here is the lowest on screen.
fn apply_bar(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let ready = state.scanner.plan().is_some() && !state.busy;
    let can_pick_best = state.scanner.best().is_some() && !state.scanner.best_is_selected();
    // A fixed height: in a bottom-up layout a growing row would slide under the bar.
    let row = vec2(ui.available_width(), 38.0);
    ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
        let width = ui.available_width() - BEST_WIDTH - ui.spacing().item_spacing.x;
        if widgets::button(ui, "Set selected", theme::colors().accent, width, ready) {
            *action = Some(Action::ApplySelected);
        }
        let green = mix(theme::colors().field, theme::colors().success, 0.5);
        if widgets::button(ui, "Best", green, BEST_WIDTH, can_pick_best) {
            state.scanner.select_best();
        }
    });

    let scanner = &state.scanner;
    let selected = scanner.selected();
    let effective = selected.and_then(|p| p.effective(scanner.choice));
    let shown = effective.unwrap_or(scanner.choice);
    let segments = FamilyChoice::ALL.map(|c| Segment {
        enabled: selected.is_none_or(|p| p.kind == Kind::Automatic || p.supports(c)),
        // While a selection forces another family, that one stays clickable
        // so the list can be switched to it.
        locked: c == scanner.choice && c == shown,
        ..Segment::new(c.label())
    });
    let index = FamilyChoice::ALL.iter().position(|c| *c == shown);
    if let Some(i) = widgets::segmented(ui, &segments, index.unwrap_or(0)) {
        state.scanner.set_choice(FamilyChoice::ALL[i]);
    }
    adapter_line(ui, state.scanner.link.as_ref());
    feedback(ui, state);
    let scanner = &state.scanner;
    if scanner.link.as_ref().is_some_and(|l| l.behind_vpn) {
        let note = "VPN is on: testing and setting your direct connection.";
        ui.label(RichText::new(note).small().color(theme::colors().warning));
    }
    if scanner.leaves_ipv6() {
        let note = "IPv6 lookups may still use your other DNS servers.";
        ui.label(RichText::new(note).small().color(theme::colors().warning));
    }
    if scanner.looks_intercepted() {
        let note = "Replies are too fast: a program on this PC may be answering them.";
        ui.label(RichText::new(note).small().color(theme::colors().warning));
    }
    if let Some(error) = &scanner.store_error {
        ui.label(RichText::new(error).color(theme::colors().danger));
    }
}

pub fn adapter_line(ui: &mut Ui, link: Option<&Link>) {
    let Some(link) = link else {
        muted(ui, "No internet connection found.");
        return;
    };
    let mut line = egui::text::LayoutJob::default();
    let mut part = |text: &str, color: Color32| {
        let font = FontId::proportional(13.0);
        line.append(text, 0.0, egui::TextFormat::simple(font, color));
    };
    let accent = mix(theme::colors().accent, theme::colors().muted, 0.35);
    part("Test on: ", theme::colors().muted);
    part(&link.name, accent);
    part("   |   ", theme::colors().border);
    part("Set on: ", theme::colors().muted);
    part(&link.name, accent);
    ui.add(egui::Label::new(line).truncate());
}

fn list(
    ui: &mut Ui,
    scanner: &mut ScannerState,
    choice: FamilyChoice,
    action: &mut Option<Action>,
) {
    let ctx = ui.ctx().clone();
    let order: Vec<Provider> = scanner.ranked(choice).into_iter().cloned().collect();
    let extras: Vec<f32> = order
        .iter()
        .map(|p| {
            let open = scanner.is_selected(p);
            let id = egui::Id::unique(("open", p.kind == Kind::Own, &p.name));
            ctx.animate_bool_with_time(id, open, ANIM) * details_height(p)
        })
        .collect();
    let total = order.len() as f32 * (ROW + GAP) + extras.iter().sum::<f32>();
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), total), Sense::hover());
    let mut above = 0.0;
    for (rank, (provider, extra)) in order.iter().zip(extras).enumerate() {
        // Each family keeps its own positions: switching slides whole lists,
        // and rows only glide when a finished test re-ranks them.
        let slot = egui::Id::unique((
            "rank",
            choice.label(),
            scanner.generation,
            provider.kind == Kind::Own,
            &provider.name,
        ));
        let y = ctx.animate_value_with_time(slot, rank as f32 * (ROW + GAP), theme::PAGE) + above;
        above += extra;
        let rect = Rect::from_min_size(area.min + vec2(0.0, y), vec2(area.width(), ROW + extra));
        if ui.is_rect_visible(rect) {
            row(ui, rect, provider, choice, scanner, action);
        }
    }
}

fn details_height(provider: &Provider) -> f32 {
    let lines = provider.ipv4.len() + provider.ipv6.len();
    let remove = if provider.kind == Kind::Own {
        30.0
    } else {
        0.0
    };
    lines as f32 * DETAIL + remove + GAP
}

/// The colour of an entry's dot and what it means.
fn origin(kind: Kind) -> (Color32, &'static str) {
    match kind {
        Kind::Builtin => (theme::colors().accent, "Built-in DNS, updated with the app"),
        Kind::Own => (theme::colors().success, "Added by you, kept across updates"),
        Kind::Automatic | Kind::Current => (theme::colors().muted, "Your connection as it is now"),
    }
}

/// Ping and loss text with the colour that rates them.
pub fn rating(quality: Quality) -> (String, Color32) {
    let Some(ping) = quality.ping_ms else {
        return ("No response".to_owned(), theme::colors().danger);
    };
    let color = match quality.grade() {
        Grade::Good => theme::colors().success,
        Grade::Fair => theme::colors().warning,
        Grade::Poor => theme::colors().danger,
    };
    let loss = quality.loss_percent;
    (format!("{ping:.0} ms, {loss:.0}% loss"), color)
}

/// The same figures the ranking uses.
fn summary(provider: &Provider, choice: FamilyChoice, scanner: &ScannerState) -> (String, Color32) {
    if !provider.supports(choice) {
        let text = if choice == FamilyChoice::Both {
            "One family only".to_owned()
        } else {
            format!("No {}", choice.label())
        };
        return (text, theme::colors().muted);
    }
    match provider.measure(choice, &scanner.results) {
        Some(quality) => rating(quality),
        None if scanner.scan.is_some() => ("Testing…".to_owned(), theme::colors().muted),
        None => ("Not tested".to_owned(), theme::colors().muted),
    }
}

fn row(
    ui: &mut Ui,
    rect: Rect,
    provider: &Provider,
    choice: FamilyChoice,
    scanner: &mut ScannerState,
    action: &mut Option<Action>,
) {
    let id = egui::Id::unique((
        "row",
        choice.label(),
        provider.kind == Kind::Own,
        &provider.name,
    ));
    let head = Rect::from_min_size(rect.min, vec2(rect.width(), ROW));
    let response = widgets::clickable(ui.interact(head, id, Sense::click()), true);
    let selected = scanner.is_selected(provider);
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
    let base = mix(theme::colors().surface, theme::colors().accent, on * 0.28);
    let fill = mix(base, theme::colors().highlight, hover * 0.06 + pressed);
    ui.painter().rect_filled(rect, theme::RADIUS, fill);
    let border = if response.has_focus() {
        theme::colors().focus
    } else {
        theme::colors().accent.gamma_multiply(on)
    };
    ui.painter().rect_stroke(
        rect,
        theme::RADIUS,
        egui::Stroke::new(1.0_f32, border),
        egui::StrokeKind::Middle,
    );

    let (text, color) = summary(provider, choice, scanner);
    let right = head.right_center() - vec2(12.0, 0.0);
    let small = FontId::proportional(13.0);
    let used = ui
        .painter()
        .text(right, Align2::RIGHT_CENTER, text, small, color);
    let clip = Rect::from_min_max(head.min, pos2(used.left() - 8.0, head.bottom()));
    let dot = head.left_center() + vec2(15.0, 0.0);
    ui.painter().with_clip_rect(ui.clip_rect()).circle_filled(
        dot,
        DOT_RADIUS,
        origin(provider.kind).0,
    );
    ui.painter()
        .with_clip_rect(clip.intersect(ui.clip_rect()))
        .text(
            head.left_center() + vec2(28.0, 0.0),
            Align2::LEFT_CENTER,
            &provider.name,
            FontId::proportional(15.0),
            theme::colors().text,
        );
    // A larger target than the dot itself, so the tooltip is easy to reach.
    let target = Rect::from_center_size(dot, vec2(18.0, 18.0));
    ui.interact(target, id.with("origin"), Sense::hover())
        .on_hover_text(origin(provider.kind).1);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &provider.name));
    if response.clicked() {
        scanner.toggle(provider);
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
        painter.text(
            at,
            Align2::LEFT_CENTER,
            address,
            font,
            theme::colors().muted,
        );
        let stats = address.parse().ok().and_then(|ip| scanner.results.get(&ip));
        if let Some((text, color)) = stats.map(|s| rating(s.into())) {
            let at = pos2(rect.right() - 12.0, y);
            let font = FontId::proportional(12.0);
            painter.text(at, Align2::RIGHT_CENTER, text, font, color);
        }
        y += DETAIL;
    }
    let open = scanner.is_selected(provider);
    if provider.kind != Kind::Own || !open {
        return;
    }
    let buttons = Rect::from_min_size(pos2(rect.left() + 12.0, y - 6.0), vec2(220.0, 30.0));
    let builder = egui::UiBuilder::new()
        .max_rect(buttons)
        .layout(Layout::left_to_right(Align::Min));
    let mut child = ui.new_child(builder);
    child.set_clip_rect(clip);
    own_buttons(&mut child, provider, scanner, action);
}

/// Edit and remove, for the user's own entries.
fn own_buttons(
    ui: &mut Ui,
    provider: &Provider,
    scanner: &mut ScannerState,
    action: &mut Option<Action>,
) {
    let idle = scanner.scan.is_none();
    if widgets::compact_button(ui, "Edit", theme::colors().field, 70.0, idle) {
        *action = Some(Action::EditProvider(provider.name.clone()));
    }
    let confirming = scanner.confirm_remove.as_ref() == Some(&provider.name);
    let (label, fill) = if confirming {
        ("Confirm remove", theme::colors().danger)
    } else {
        ("Remove", theme::colors().field)
    };
    if widgets::compact_button(ui, label, fill, 140.0, idle) {
        if confirming {
            *action = Some(Action::RemoveProvider(provider.name.clone()));
        } else {
            scanner.confirm_remove = Some(provider.name.clone());
        }
    }
}
