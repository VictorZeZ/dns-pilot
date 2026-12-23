use super::worker::Outcome;
use crate::domain::{DnsConfig, DnsStatus, IpFamily};

pub enum Action {
    Refresh,
    Apply,
    Clear,
    InstallUpdate,
    /// Paste the clipboard into the preferred (0) or alternate (1) field.
    Paste(usize),
}

pub enum Notice {
    Success(String),
    Error(String),
}

pub struct AppState {
    pub adapters: Vec<String>,
    pub selected: Option<String>,
    pub family: IpFamily,
    /// [preferred, alternate] text for IPv4 and IPv6, kept separately.
    pub inputs: [[String; 2]; 2],
    pub status: DnsStatus,
    pub notice: Option<Notice>,
    pub busy: bool,
    pub update: Option<crate::update::Ready>,
    pub current: Option<String>,
    /// Field index and message of a rejected paste.
    pub paste_error: Option<(usize, String)>,
    pub show_logs: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            adapters: Vec::new(),
            selected: None,
            family: IpFamily::V4,
            inputs: Default::default(),
            status: DnsStatus::default(),
            notice: None,
            busy: false,
            update: None,
            current: None,
            paste_error: None,
            show_logs: false,
        }
    }
}

impl AppState {
    pub fn config(&self) -> Result<DnsConfig, String> {
        let [primary, secondary] = &self.inputs[self.family as usize];
        DnsConfig::parse(self.family, primary, secondary)
    }

    /// Fills a field only if the text is an address of the selected family.
    pub(super) fn paste(&mut self, field: usize, text: &str) {
        let text = text.trim();
        if DnsConfig::parse(self.family, text, "").is_ok() {
            self.inputs[self.family as usize][field] = text.to_owned();
            self.paste_error = None;
        } else {
            let message = format!("Can’t paste: the clipboard is not an {} address.", self.family.label());
            self.paste_error = Some((field, message));
        }
    }

    pub(super) fn absorb(&mut self, outcome: Outcome) {
        self.adapters = outcome.adapters;
        self.selected = outcome.selected;
        self.status = outcome.status;
        self.current = outcome.current;
        match &outcome.result {
            Err(e) => crate::journal::add(format!("Error: {e}")),
            Ok(Some(message)) => crate::journal::add(message),
            Ok(None) => crate::journal::add(format!("Found {} adapter(s)", self.adapters.len())),
        }
        self.notice = match outcome.result {
            Err(e) => Some(Notice::Error(e.to_string())),
            Ok(message) => message.map(|m| Notice::Success(m.into())),
        };
    }
}
