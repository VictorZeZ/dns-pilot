use super::worker::Outcome;
use crate::domain::{DnsConfig, DnsStatus, IpFamily};

pub enum Action {
    Refresh,
    Apply,
    Clear,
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
            show_logs: false,
        }
    }
}

impl AppState {
    pub fn config(&self) -> Result<DnsConfig, String> {
        let [primary, secondary] = &self.inputs[self.family as usize];
        DnsConfig::parse(self.family, primary, secondary)
    }

    pub(super) fn absorb(&mut self, outcome: Outcome) {
        self.adapters = outcome.adapters;
        self.selected = outcome.selected;
        self.status = outcome.status;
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
