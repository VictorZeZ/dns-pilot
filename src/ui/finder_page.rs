//! Game picker, search controls and the ranked results.
use super::dns_page::{feedback, muted};
use super::scanner_page::adapter_line;
use super::settings_page::title;
use super::{theme, widgets};
use crate::app::{Action, AppState, Findings, GameFindings, MatchStatus};
use crate::domain::{
    Failure, GAMES, Game, Kind, MAX_SELECTED, Problem, Standing, Verdict, unfixable,
};
use eframe::egui::{self, ImageSource, Rect, RichText, Sense, Ui, include_image, vec2};

const COLUMNS: usize = 3;
const TILE: f32 = 52.0;
const GAP: f32 = 6.0;
const SET_WIDTH: f32 = 50.0;
const DETAILS_WIDTH: f32 = 64.0;
/// Kept free so the scroll bar never covers the cards.
const SCROLLBAR: f32 = 10.0;

pub fn show(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    title(ui, "Finder");
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width() - SCROLLBAR);
            games(ui, state);
            controls(ui, state, action);
            adapter_line(ui, state.scanner.link.as_ref());
            if state.finder.selected.contains(&"lol") {
                widgets::card(ui, |ui| match_ping(ui, state.match_status));
            }
            if let Some(error) = &state.finder.error {
                ui.label(RichText::new(error).color(theme::colors().danger));
            }
            feedback(ui, state);
            results(ui, state, action);
        });
}

fn icon(id: &str) -> ImageSource<'static> {
    match id {
        "steam" => include_image!("../../assets/finder/steam.svg"),
        "epic" => include_image!("../../assets/finder/epic.svg"),
        "riot" => include_image!("../../assets/finder/riot.svg"),
        "battlenet" => include_image!("../../assets/finder/battlenet.svg"),
        "ea" => include_image!("../../assets/finder/ea.svg"),
        "ubisoft" => include_image!("../../assets/finder/ubisoft.svg"),
        "rockstar" => include_image!("../../assets/finder/rockstar.svg"),
        "lol" => include_image!("../../assets/finder/lol.svg"),
        "valorant" => include_image!("../../assets/finder/valorant.svg"),
        "warframe" => include_image!("../../assets/finder/warframe.svg"),
        _ => include_image!("../../assets/finder/fortnite.svg"),
    }
}

fn games(ui: &mut Ui, state: &mut AppState) {
    let finder = &mut state.finder;
    let width = (ui.available_width() - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
    let rows = GAMES.len().div_ceil(COLUMNS);
    let height = rows as f32 * (TILE + GAP) - GAP;
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    for (i, Game { id, name }) in GAMES.iter().enumerate() {
        let column = (i % COLUMNS) as f32;
        let row = (i / COLUMNS) as f32;
        let min = area.min + vec2(column * (width + GAP), row * (TILE + GAP));
        let rect = Rect::from_min_size(min, vec2(width, TILE));
        let selected = finder.selected.contains(id);
        let supported = finder.supports(id);
        let full = finder.selected.len() >= MAX_SELECTED;
        let enabled = supported && !finder.running() && (selected || !full);
        let response = widgets::tile(ui, rect, icon(id), name, selected, enabled);
        if response.clicked() {
            finder.toggle(id);
        }
        if !supported {
            response.on_hover_text(format!("{name}: no host list yet"));
        } else {
            response.on_hover_text(*name);
        }
    }
    let count = finder.selected.len();
    muted(ui, &format!("{count} of {MAX_SELECTED} selected"));
}

fn controls(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let width = ui.available_width();
    let colors = theme::colors();
    if state.finder.running() {
        if widgets::button(ui, "Stop search", colors.danger, width, true) {
            *action = Some(Action::StopSearch);
        }
        widgets::progress_bar(ui, state.finder.progress());
        if let Some(activity) = state.finder.activity() {
            let text = RichText::new(activity).small().color(colors.muted);
            ui.add(egui::Label::new(text).truncate());
        }
        return;
    }
    let ready = !state.finder.selected.is_empty() && state.scanner.scan.is_none();
    if widgets::button(ui, "Find DNS", colors.accent, width, ready) {
        *action = Some(Action::StartSearch);
    }
}

/// The ping the game itself measured. DNS plays no part in match traffic.
fn match_ping(ui: &mut Ui, status: Option<MatchStatus>) {
    let colors = theme::colors();
    let (text, color) = match status {
        Some(MatchStatus { ping, live: true }) => (
            format!("In match now: {} ms", ping.latest_ms),
            colors.success,
        ),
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

fn results(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let Some(findings) = &state.finder.findings else {
        return;
    };
    notes(ui, findings);
    if let Some(link) = &state.scanner.link {
        if link.behind_vpn {
            warning(ui, "VPN is on: tested and sets your direct connection.");
        }
        // Only IPv4 is tested and set.
        if !link.manual.v6.is_empty() || link.automatic.iter().any(std::net::IpAddr::is_ipv6) {
            warning(ui, "IPv6 lookups may still use your other DNS servers.");
        }
    }
    let mut toggled = None;
    for standing in &findings.ranking {
        let dns = standing.dns;
        let settable = !state.busy && state.finder_plan(dns).is_some();
        widgets::card(ui, |ui| {
            if heading(ui, findings, standing, settable, action) {
                toggled = Some(dns);
            }
            if state.finder.open == Some(dns) {
                for game in &findings.games {
                    details(ui, game, dns);
                }
            }
        });
    }
    if let Some(dns) = toggled {
        state.finder.open = (state.finder.open != Some(dns)).then_some(dns);
    }
}

fn warning(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::colors().warning));
}

/// What DNS cannot do for the searched games.
fn notes(ui: &mut Ui, findings: &Findings) {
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

/// Name, verdict and the set button; returns true when details are toggled.
fn heading(
    ui: &mut Ui,
    findings: &Findings,
    standing: &Standing,
    settable: bool,
    action: &mut Option<Action>,
) -> bool {
    let colors = theme::colors();
    let Some((kind, name)) = findings.dns.get(standing.dns) else {
        return false;
    };
    let games = findings.games.len();
    let (verdict, color) = match standing.likely {
        0 => ("Blocked".to_owned(), colors.danger),
        n if n == games => ("Likely opens".to_owned(), colors.success),
        n => (format!("Likely opens {n} of {games}"), colors.warning),
    };
    let mut toggled = false;
    ui.horizontal(|ui| {
        let buttons = SET_WIDTH + DETAILS_WIDTH + 2.0 * ui.spacing().item_spacing.x;
        let width = ui.available_width() - buttons;
        ui.vertical(|ui| {
            ui.set_width(width);
            let label = RichText::new(name).color(colors.text);
            ui.add(egui::Label::new(label).truncate());
            let summary = RichText::new(verdict);
            ui.label(summary.small().color(color));
        });
        toggled = widgets::compact_button(ui, "Details", colors.field, DETAILS_WIDTH, true);
        // "Current DNS" is already set.
        if *kind != Kind::Current
            && widgets::compact_button(ui, "Set", colors.accent, SET_WIDTH, settable)
        {
            *action = Some(Action::ApplyFound(standing.dns));
        }
    });
    toggled
}

fn details(ui: &mut Ui, game: &GameFindings, dns: usize) {
    let Some(report) = game.reports.get(dns) else {
        return;
    };
    let profile = &game.profile;
    let verdict = match report.verdict {
        Verdict::Likely => "Likely",
        Verdict::Blocked => "Blocked",
    };
    muted(
        ui,
        &format!("{} {}: {verdict}", profile.name, profile.region),
    );
    for (host, problem) in &report.problems {
        if let Some(target) = profile.hosts.get(*host) {
            let text = format!("{}: {}", target.host, describe(*problem));
            ui.label(RichText::new(text).small().color(theme::colors().danger));
        }
    }
    for (host, problem) in &report.warnings {
        if let Some(target) = profile.hosts.get(*host) {
            let text = format!("Optional {}: {}", target.host, describe(*problem));
            warning(ui, &text);
        }
    }
    for host in &report.unclear {
        if let Some(target) = profile.hosts.get(*host) {
            warning(ui, &format!("{}: 403 on every DNS, unclear.", target.host));
        }
    }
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
