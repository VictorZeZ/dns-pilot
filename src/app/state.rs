use super::scanner::ScannerState;
use super::store;
use super::worker::Outcome;
use crate::domain::{DnsConfig, DnsStatus, IpFamily};

pub enum Action {
    Refresh,
    Apply,
    Clear,
    InstallUpdate,
    Paste(Slot),
    StartScan,
    StopScan,
    ApplySelected,
    AddProvider,
    RemoveProvider(String),
}

/// A text field the clipboard can be pasted into.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Slot {
    /// Preferred (0) or alternate (1) on the DNS page.
    Dns(usize),
    CustomName,
    Custom(IpFamily, usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Page {
    Dns,
    Scanner,
    Log,
}

impl Page {
    pub const ALL: [Self; 3] = [Self::Dns, Self::Scanner, Self::Log];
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
    /// Field and message of a rejected paste.
    pub paste_error: Option<(Slot, String)>,
    pub page: Page,
    pub scanner: ScannerState,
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
            page: Page::Dns,
            scanner: ScannerState::new(store::load()),
        }
    }
}

impl AppState {
    pub fn config(&self) -> Result<DnsConfig, String> {
        let [primary, secondary] = &self.inputs[self.family as usize];
        DnsConfig::parse(self.family, primary, secondary)
    }

    /// Fills an address field only if the text is an address of its family.
    pub(super) fn paste(&mut self, slot: Slot, text: &str) {
        let text = text.trim();
        let (family, value) = match slot {
            Slot::Dns(i) => (self.family, &mut self.inputs[self.family as usize][i]),
            Slot::Custom(family, i) => (family, &mut self.scanner.form.inputs[family as usize][i]),
            Slot::CustomName => {
                self.scanner.form.name = text.to_owned();
                return;
            }
        };
        if DnsConfig::parse(family, text, "").is_ok() {
            *value = text.to_owned();
            self.paste_error = None;
        } else {
            let label = family.label();
            let message = format!("Can’t paste: the clipboard is not an {label} address.");
            self.paste_error = Some((slot, message));
        }
    }

    pub(super) fn absorb(&mut self, outcome: Outcome) {
        self.adapters = outcome.adapters;
        self.selected = outcome.selected;
        self.status = outcome.status;
        self.current = outcome.current;
        self.scanner.set_link(outcome.link);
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
