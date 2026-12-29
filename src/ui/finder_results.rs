//! Step two of the finder: the ranked DNS list and "Set selected".
use super::dns_page::{feedback, muted};
use super::scanner_page::{adapter_line, rating};
use super::settings_page::title;
use super::theme::{self, ANIM, HOVER, mix};
use super::widgets;
use crate::app::{Action, AppState, Findings, MatchStatus};
use crate::domain::{Failure, GAMES, Problem, Standing, unfixable};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Rect, RichText, Sense, Ui, pos2, vec2,
};

const ROW: f32 = 52.0;
const LINE: f32 = 18.0;
const GAP: f32 = 6.0;
const BEST_WIDTH: f32 = 70.0;
const SCROLLBAR: f32 = 10.0;

pub fn show(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    heading(ui, state);
    adapter_line(ui, state.scanner.link.as_ref());
    if state.finder.running() {
        searching(ui, state, action);
        return;
    }
    if let Some(error) = &state.finder.error {
        ui.label(RichText::new(error).color(theme::colors().danger));
    }
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        apply_bar(ui, state, action);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - SCROLLBAR);
                    list(ui, state);
                });
        });
    });
}

/// Back button and what these results are for.
fn heading(ui: &mut Ui, state: &mut AppState) {
    let mut back = false;
    ui.horizontal(|ui| {
        let icon = egui::include_image!("../../assets/back.svg");
        back = widgets::icon_button(ui, icon, "Back", theme::colors().surface, 0.0, true);
        title(ui, "Results");
    });
    let names: Vec<&str> = GAMES
        .iter()
        .filter(|g| state.finder.searched.contains(&g.id))
        .map(|g| g.name)
        .collect();
    muted(ui, &format!("Tested for: {}", names.join(", ")));
    if back {
        state.finder.back();
    }
}

fn searching(ui: &mut Ui, state: &AppState, action: &mut Option<Action>) {
    let colors = theme::colors();
    widgets::progress_bar(ui, state.finder.progress());
    let activity = state.finder.activity();
    let text = activity.unwrap_or_else(|| "Measuring ping…".to_owned());
    ui.add(egui::Label::new(RichText::new(text).small().color(colors.muted)).truncate());
    let width = ui.available_width();
    if widgets::button(ui, "Stop search", colors.danger, width, true) {
        *action = Some(Action::StopSearch);
    }
}

/// Drawn bottom-up: the first item here is the lowest on screen.
fn apply_bar(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let finder = &state.finder;
    let chosen = finder.chosen;
    let ready = !state.busy && chosen.is_some_and(|dns| state.finder_plan(dns).is_some());
    let best = finder.best();
    let mut pick_best = false;
    let row = vec2(ui.available_width(), 38.0);
    ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
        let width = ui.available_width() - BEST_WIDTH - ui.spacing().item_spacing.x;
        if widgets::button(ui, "Set selected", theme::colors().accent, width, ready)
            && let Some(dns) = chosen
        {
            *action = Some(Action::ApplyFound(dns));
        }
        let green = mix(theme::colors().field, theme::colors().success, 0.5);
        let can_pick = best.is_some() && best != chosen;
        pick_best = widgets::button(ui, "Best", green, BEST_WIDTH, can_pick);
    });
    if pick_best {
        state.finder.chosen = best;
    }
    feedback(ui, state);
}

fn warning(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::colors().warning));
}

fn list(ui: &mut Ui, state: &mut AppState) {
    let Some(findings) = &state.finder.findings else {
        return;
    };
    // Fades in when the search finishes.
    let id = ui.scope_id().with("appear");
    ui.set_opacity(ui.ctx().animate_bool_with_time(id, true, theme::PAGE));
    if state.finder.searched.contains(&"lol") {
        widgets::card(ui, |ui| match_ping(ui, state.match_status));
    }
    notes(ui, state, findings);
    let mut clicked = None;
    for standing in &findings.ranking {
        if row(
            ui,
            findings,
            standing,
            state.finder.chosen == Some(standing.dns),
        ) {
            clicked = Some(standing.dns);
        }
    }
    if let Some(dns) = clicked {
        state.finder.chosen = (state.finder.chosen != Some(dns)).then_some(dns);
    }
}

/// The ping the game itself measured. DNS plays no part in match traffic.
fn match_ping(ui: &mut Ui, status: Option<MatchStatus>) {
    let colors = theme::colors();
    let (text, color) = match status {
        Some(MatchStatus { ping, live: true }) => {
            let text = format!("In match now: {} ms", ping.latest_ms);
            (text, colors.success)
        }
        Some(MatchStatus { ping, live: false }) => {
            let text = format!("Last match: {} ms on average", ping.average_ms);
            (text, colors.text)
        }
        None => ("Play a match to see your ping.".to_owned(), colors.muted),
    };
    ui.label(RichText::new(text).color(color));
    let note = "Read from the game’s log. DNS does not change match ping.";
    ui.label(RichText::new(note).small().color(colors.muted));
}

/// What affects how far these results can be trusted.
fn notes(ui: &mut Ui, state: &AppState, findings: &Findings) {
    if let Some(link) = &state.scanner.link {
        if link.behind_vpn {
            warning(ui, "VPN is on: tested and sets your direct connection.");
        }
        // Only IPv4 is tested and set.
        if !link.manual.v6.is_empty() || link.automatic.iter().any(std::net::IpAddr::is_ipv6) {
            warning(ui, "IPv6 lookups may still use your other DNS servers.");
        }
    }
    for game in &findings.games {
        let profile = &game.profile;
        let name = format!("{} {}", profile.name, profile.region);
        if let Some(note) = &profile.note {
            warning(ui, &format!("{name}: {note}"));
        }
        for host in unfixable(&game.reports) {
            if let Some(target) = profile.hosts.get(host) {
                let text = format!("{name}: no tested DNS fixes {}.", target.host);
                warning(ui, &text);
            }
        }
    }
}

fn verdict(likely: usize, games: usize) -> (String, Color32) {
    let colors = theme::colors();
    match likely {
        0 => ("Blocked".to_owned(), colors.danger),
        n if n == games => ("Likely opens".to_owned(), colors.success),
        n => (format!("Likely opens {n} of {games}"), colors.warning),
    }
}

/// One DNS with its ping, loss and verdict; returns true when clicked.
fn row(ui: &mut Ui, findings: &Findings, standing: &Standing, selected: bool) -> bool {
    let Some(provider) = findings.dns.get(standing.dns) else {
        return false;
    };
    let colors = theme::colors();
    let id = ui.scope_id().with(("found", standing.dns));
    let lines = details(findings, standing.dns);
    let open = ui
        .ctx()
        .animate_bool_with_time(id.with("on"), selected, ANIM);
    let extra = open * (lines.len() as f32 * LINE + GAP);
    let size = vec2(ui.available_width(), ROW + extra);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let head = Rect::from_min_size(rect.min, vec2(rect.width(), ROW));
    let response = widgets::clickable(ui.interact(head, id, Sense::click()), true);
    let hover = ui
        .ctx()
        .animate_bool_with_time(id, response.hovered(), HOVER);
    let pressed = if response.is_pointer_button_down_on() {
        0.1
    } else {
        0.0
    };
    let base = mix(colors.surface, colors.accent, open * 0.28);
    let fill = mix(base, colors.highlight, hover * 0.06 + pressed);
    ui.painter().rect_filled(rect, theme::RADIUS, fill);
    let border = if response.has_focus() {
        colors.focus
    } else {
        colors.accent.gamma_multiply(open)
    };
    let stroke = egui::Stroke::new(1.0_f32, border);
    ui.painter()
        .rect_stroke(rect, theme::RADIUS, stroke, egui::StrokeKind::Middle);

    let (ping, ping_color) = standing
        .quality
        .map_or_else(|| ("Not measured".to_owned(), colors.muted), rating);
    let (opens, opens_color) = verdict(standing.likely, findings.games.len());
    let right = pos2(head.right() - 12.0, head.center().y);
    let font = FontId::proportional(13.0);
    let painter = ui.painter();
    let at = right - vec2(0.0, 9.0);
    let first = painter.text(at, Align2::RIGHT_CENTER, ping, font.clone(), ping_color);
    let at = right + vec2(0.0, 9.0);
    let second = painter.text(at, Align2::RIGHT_CENTER, opens, font, opens_color);
    let edge = first.left().min(second.left()) - 8.0;
    let clip = Rect::from_min_max(head.min, pos2(edge, head.bottom()));
    ui.painter()
        .with_clip_rect(clip.intersect(ui.clip_rect()))
        .text(
            head.left_center() + vec2(12.0, 0.0),
            Align2::LEFT_CENTER,
            &provider.name,
            FontId::proportional(15.0),
            colors.text,
        );
    let inside = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if open > 0.0 {
        for (i, (text, color)) in lines.into_iter().enumerate() {
            let at = rect.min + vec2(12.0, ROW + (i as f32 + 0.5) * LINE);
            let font = FontId::proportional(12.0);
            inside.text(at, Align2::LEFT_CENTER, text, font, color);
        }
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, &provider.name)
    });
    response.clicked()
}

/// The addresses, then every host that did not simply work.
fn details(findings: &Findings, dns: usize) -> Vec<(String, Color32)> {
    let colors = theme::colors();
    let mut lines = Vec::new();
    if let Some(provider) = findings.dns.get(dns) {
        lines.push((provider.ipv4.join(", "), colors.muted));
    }
    for game in &findings.games {
        let Some(report) = game.reports.get(dns) else {
            continue;
        };
        let host = |i: usize| game.profile.hosts.get(i).map(|h| h.host.as_str());
        let bad = report.problems.iter().map(|p| (p, colors.danger));
        let minor = report.warnings.iter().map(|p| (p, colors.warning));
        for ((i, problem), color) in bad.chain(minor) {
            if let Some(name) = host(*i) {
                lines.push((format!("{name}: {}", describe(*problem)), color));
            }
        }
        for name in report.unclear.iter().filter_map(|i| host(*i)) {
            lines.push((format!("{name}: 403 everywhere"), colors.warning));
        }
    }
    lines
}

fn describe(problem: Problem) -> String {
    match problem {
        Problem::Refused(status) => format!("refused ({status})"),
        Problem::Unreachable(failure) => match failure {
            Failure::NoDnsReply => "DNS did not answer",
            Failure::NoAddress => "no public address",
            Failure::Connect => "cannot connect",
            Failure::Tls => "secure connection failed",
            Failure::NoHttpReply => "no reply",
        }
        .to_owned(),
    }
}
