use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

/// What closing the window does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CloseAction {
    #[default]
    Ask,
    Tray,
    Exit,
}

impl CloseAction {
    pub const ALL: [Self; 3] = [Self::Ask, Self::Tray, Self::Exit];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => "Ask",
            Self::Tray => "Tray",
            Self::Exit => "Exit",
        }
    }

    /// The next step when the window is asked to close. Without a tray icon
    /// the window is never hidden, as nothing could bring it back.
    pub fn step(self, tray: bool, task_running: bool) -> CloseStep {
        match self {
            Self::Ask if tray => CloseStep::Choose,
            Self::Tray if tray => CloseStep::Hide,
            _ => CloseStep::exit(task_running),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseStep {
    Choose,
    Hide,
    ConfirmStop,
    Exit,
}

impl CloseStep {
    /// Leaving never interrupts a running task without a confirmation.
    pub fn exit(task_running: bool) -> Self {
        if task_running {
            Self::ConfirmStop
        } else {
            Self::Exit
        }
    }
}

/// The user's preferences. Missing fields take their defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub check_on_startup: bool,
    pub close_action: CloseAction,
    /// Release the user chose not to be reminded of in the header.
    pub skipped_version: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            check_on_startup: true,
            close_action: CloseAction::Ask,
            skipped_version: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_take_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert_eq!(settings.theme, ThemeChoice::Light);
        assert!(settings.check_on_startup);
        assert_eq!(settings.skipped_version, None);
        assert_eq!(settings.close_action, CloseAction::Ask);
    }

    #[test]
    fn closing_never_loses_the_window_or_a_task() {
        assert_eq!(CloseAction::Ask.step(true, true), CloseStep::Choose);
        assert_eq!(CloseAction::Tray.step(true, true), CloseStep::Hide);
        assert_eq!(CloseAction::Exit.step(true, true), CloseStep::ConfirmStop);
        assert_eq!(CloseAction::Exit.step(true, false), CloseStep::Exit);
        assert_eq!(CloseAction::Tray.step(false, false), CloseStep::Exit);
    }
}
