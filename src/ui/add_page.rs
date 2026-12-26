//! Form for adding the user's own DNS.
use super::{theme, widgets};
use crate::app::{Action, AppState, Slot};
use crate::domain::IpFamily;
use eframe::egui::{self, RichText, Ui};

pub fn show(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let title = if state.scanner.form.editing.is_some() {
        "Edit DNS"
    } else {
        "Add a DNS"
    };
    ui.label(
        RichText::new(title)
            .size(20.0)
            .strong()
            .color(theme::colors().text),
    );
    egui::ScrollArea::vertical().show(ui, |ui| {
        widgets::card(ui, |ui| fields(ui, state, action));
        if let Some(error) = &state.scanner.form.error {
            ui.label(RichText::new(&error.message).color(theme::colors().danger));
        }
        ui.horizontal(|ui| {
            let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            if widgets::button(ui, "Cancel", theme::colors().surface, width, true) {
                state.scanner.cancel_form();
            }
            let form = &state.scanner.form;
            let filled = form.inputs.iter().flatten().any(|s| !s.trim().is_empty());
            let ready = !form.name.trim().is_empty() && filled;
            if widgets::button(ui, "Save", theme::colors().accent, width, ready) {
                *action = Some(Action::AddProvider);
            }
        });
    });
}

fn fields(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let mut changed = field(
        ui,
        state,
        action,
        Slot::CustomName,
        "Name (required)",
        "My DNS",
    );
    for family in [IpFamily::V4, IpFamily::V6] {
        let (first, second) = family.example();
        for (i, (kind, hint)) in [("preferred", first), ("alternate (optional)", second)]
            .into_iter()
            .enumerate()
        {
            let label = format!("{} {kind}", family.label());
            changed |= field(ui, state, action, Slot::Custom(family, i), &label, hint);
        }
    }
    ui.label(
        RichText::new("Fill IPv4, IPv6 or both.")
            .small()
            .color(theme::colors().muted),
    );
    if changed {
        state.scanner.form.error = None;
        state.paste_error = None;
    }
}

/// One labelled input with its paste error; returns true when edited.
fn field(
    ui: &mut Ui,
    state: &mut AppState,
    action: &mut Option<Action>,
    slot: Slot,
    label: &str,
    hint: &str,
) -> bool {
    let form = &mut state.scanner.form;
    let value = match slot {
        Slot::Custom(family, i) => &mut form.inputs[family as usize][i],
        _ => &mut form.name,
    };
    let (paste, changed) = widgets::field(ui, label, value, hint);
    if paste {
        *action = Some(Action::Paste(slot));
    }
    if let Some((_, message)) = state.paste_error.as_ref().filter(|(s, _)| *s == slot) {
        ui.label(RichText::new(message).color(theme::colors().danger));
    }
    changed
}
