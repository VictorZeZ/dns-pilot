//! Step one of the finder: pick games and apps. Step two is `finder_results`.
use super::dns_page::muted;
use super::scanner_page::adapter_line;
use super::settings_page::title;
use super::{finder_results, pager, theme, widgets};
use crate::app::{Action, AppState, Finder};
use crate::domain::{GAMES, Game, MAX_SELECTED};
use eframe::egui::{self, ImageSource, Rect, RichText, Sense, Ui, include_image, vec2};

const COLUMNS: usize = 3;
const TILE: f32 = 56.0;
const GAP: f32 = 6.0;
/// Kept free so the scroll bar never covers the tiles.
const SCROLLBAR: f32 = 10.0;

pub fn show(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let area = ui.max_rect().expand(pager::PADDING);
    let index = usize::from(state.finder.in_results);
    pager::show(ui, area, "finder", index, |ui, step| {
        if step == 0 {
            picker(ui, state, action);
        } else {
            finder_results::show(ui, state, action);
        }
    });
}

fn picker(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    title(ui, "Finder");
    muted(ui, &format!("Choose up to {MAX_SELECTED} games or apps."));
    let count = state.finder.selected.len();
    let label = format!("Find DNS ({count} selected)");
    let ready = count > 0 && state.scanner.scan.is_none();
    let width = ui.available_width();
    if widgets::button(ui, &label, theme::colors().accent, width, ready) {
        *action = Some(Action::StartSearch);
    }
    adapter_line(ui, state.scanner.link.as_ref());
    if let Some(error) = &state.finder.error {
        ui.label(RichText::new(error).color(theme::colors().danger));
    }
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width() - SCROLLBAR);
            muted(ui, "Games");
            tiles(ui, &mut state.finder, false);
            muted(ui, "Apps");
            tiles(ui, &mut state.finder, true);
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

fn tiles(ui: &mut Ui, finder: &mut Finder, apps: bool) {
    let list: Vec<&Game> = GAMES.iter().filter(|g| g.app == apps).collect();
    let width = (ui.available_width() - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
    let rows = list.len().div_ceil(COLUMNS);
    let height = rows as f32 * (TILE + GAP) - GAP;
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    for (i, Game { id, name, .. }) in list.into_iter().enumerate() {
        let column = (i % COLUMNS) as f32;
        let row = (i / COLUMNS) as f32;
        let min = area.min + vec2(column * (width + GAP), row * (TILE + GAP));
        let rect = Rect::from_min_size(min, vec2(width, TILE));
        let selected = finder.selected.contains(id);
        let supported = finder.supports(id);
        let full = finder.selected.len() >= MAX_SELECTED;
        let enabled = supported && (selected || !full);
        let response = widgets::tile(ui, rect, icon(id), name, selected, enabled);
        if response.clicked() {
            finder.toggle(id);
        }
        if supported {
            response.on_hover_text(*name);
        } else {
            response.on_hover_text(format!("{name}: no host list yet"));
        }
    }
}
