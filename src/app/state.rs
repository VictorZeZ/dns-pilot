use super::finder::Finder;
use super::monitor::MatchStatus;
use super::scanner::{Plan, ScannerState};
use super::shell::{Prompt, TrayMenu};
use super::store;
use super::updater::{UpdateStatus, Updater};
use super::worker::Outcome;
use crate::domain::{CloseAction, DnsConfig, DnsStatus, IpFamily, Settings, ThemeChoice};

pub enum Action {
    Refresh,
    Apply,
    Clear,
    CheckUpdate,
    DownloadUpdate,
    CancelDownload,
    SkipUpdate,
    InstallUpdate,
    SetTheme(ThemeChoice),
    SetStartupCheck(bool),
    Paste(Slot),
    StartScan,
    StopScan,
    ApplySelected,
    AddProvider,
    RemoveProvider(String),
    EditProvider(String),
    SetOnClose(CloseAction),
    /// The answer to "tray or exit".
    ChooseClose(CloseAction),
    ConfirmExit,
    DismissPrompt,
    OpenWindow,
    OpenSettings,
    StopTask,
    StartSearch,
    StopSearch,
    /// Sets a search result, by its index in the findings.
    ApplyFound(usize),
    Exit,
}

/// Work that exiting would interrupt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Task {
    Test,
    Search,
    Download,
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
    Finder,
    Settings,
}

impl Page {
    pub const ALL: [Self; 4] = [Self::Dns, Self::Scanner, Self::Finder, Self::Settings];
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
    /// The running job changes DNS, not only reads it.
    pub writing: bool,
    pub updater: Updater,
    pub settings: Settings,
    /// The activity log is open on top of the settings.
    pub showing_log: bool,
    pub current: Option<String>,
    /// Field and message of a rejected paste.
    pub paste_error: Option<(Slot, String)>,
    pub page: Page,
    pub scanner: ScannerState,
    pub finder: Finder,
    /// Round trip to the internet right now; None when nothing answers.
    pub ping_ms: Option<u32>,
    pub match_status: Option<MatchStatus>,
    pub prompt: Option<Prompt>,
    pub tray_menu: Option<TrayMenu>,
    pub tray_available: bool,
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
            writing: false,
            updater: Updater::default(),
            settings: store::load_settings(),
            showing_log: false,
            current: None,
            paste_error: None,
            page: Page::Dns,
            scanner: ScannerState::new(store::load()),
            finder: Finder::default(),
            ping_ms: None,
            match_status: None,
            prompt: None,
            tray_menu: None,
            tray_available: false,
        }
    }
}

impl AppState {
    pub fn config(&self) -> Result<DnsConfig, String> {
        let [primary, secondary] = &self.inputs[self.family as usize];
        DnsConfig::parse(self.family, primary, secondary)
    }

    pub fn running_task(&self) -> Option<Task> {
        if self.scanner.scan.is_some() {
            Some(Task::Test)
        } else if self.finder.running() {
            Some(Task::Search)
        } else if matches!(self.updater.status, UpdateStatus::Downloading { .. }) {
            Some(Task::Download)
        } else {
            None
        }
    }

    /// What setting a search result would do; None when already in effect.
    pub fn finder_plan(&self, dns: usize) -> Option<Plan> {
        let provider = self.finder.findings.as_ref()?.dns.get(dns)?;
        self.scanner.plan_v4(provider.kind, &provider.name)
    }

    /// The new version to offer in the header, unless the user skipped it.
    pub fn offered_version(&self) -> Option<&str> {
        let version = self.updater.pending_version()?;
        let skipped = self.settings.skipped_version.as_deref() == Some(version);
        (!skipped).then_some(version)
    }

    pub(super) fn save_settings(&mut self) {
        if let Err(message) = store::save_settings(&self.settings) {
            crate::journal::add(format!("Error: {message}"));
            self.notice = Some(Notice::Error(message));
        }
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
