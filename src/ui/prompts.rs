//! The wording of each question the app asks in a modal.
use super::modal::{self, Modal, Reply, Style};
use crate::app::{Action, AppState, Prompt, Task};
use crate::domain::CloseAction;
use eframe::egui::Ui;

pub fn show(ui: &mut Ui, state: &mut AppState, action: &mut Option<Action>) {
    let task = state.running_task();
    let Some(prompt) = &mut state.prompt else {
        return;
    };
    match prompt {
        Prompt::Close { remember } => {
            let reply = modal::show(
                ui,
                Modal {
                    id: "close",
                    title: "Close DNS Pilot?",
                    body: "It can keep running in the tray.",
                    buttons: &[
                        ("Minimize to tray", Style::Primary),
                        ("Exit", Style::Neutral),
                    ],
                    option: Some(("Remember my choice", remember)),
                    footnote: Some("You can change this later in Settings."),
                    // Exiting with a task running asks once more.
                    followed_by: task.map(|_| 1),
                },
            );
            match reply {
                Some(Reply::Button(0)) => *action = Some(Action::ChooseClose(CloseAction::Tray)),
                Some(Reply::Button(_)) => *action = Some(Action::ChooseClose(CloseAction::Exit)),
                Some(Reply::Dismissed) => *action = Some(Action::DismissPrompt),
                None => {}
            }
        }
        Prompt::StopTask { .. } => {
            let body = match task {
                Some(Task::Test) => "A DNS test is running and will be stopped.",
                Some(Task::Search) => "A game search is running and will be stopped.",
                Some(Task::Download) => "An update is downloading and will be cancelled.",
                // It finished while the question was open.
                None => "Nothing is running any more.",
            };
            let reply = modal::show(
                ui,
                Modal {
                    id: "stop_task",
                    title: "Stop and exit?",
                    body,
                    buttons: &[("Stop and exit", Style::Danger), ("Cancel", Style::Neutral)],
                    option: None,
                    footnote: None,
                    followed_by: None,
                },
            );
            match reply {
                Some(Reply::Button(0)) => *action = Some(Action::ConfirmExit),
                Some(_) => *action = Some(Action::DismissPrompt),
                None => {}
            }
        }
    }
}
