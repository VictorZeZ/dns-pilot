//! Scanner page state: the list, the test results and the add form.
use super::scan::{Event, Scan};
use super::store::{self, Store};
use crate::domain::{
    Depth, DnsConfig, FamilyChoice, InvalidProvider, IpFamily, Kind, Link, Provider, Stats,
    same_name,
};
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::mpsc::TryRecvError;

const WITHOUT_DNS: &str = "Without DNS";
const CURRENT_DNS: &str = "Current DNS";
/// Real servers are rarely this close; a local interceptor is.
const LOCAL_REPLY_MS: f32 = 3.0;

/// What "Set selected" will do.
pub enum Plan {
    Set(Vec<DnsConfig>),
    Reset(Vec<IpFamily>),
}

#[derive(Default)]
pub struct CustomForm {
    pub name: String,
    /// [preferred, alternate] text for IPv4 and IPv6.
    pub inputs: [[String; 2]; 2],
    pub error: Option<InvalidProvider>,
}

pub struct ScannerState {
    pub providers: Vec<Provider>,
    pub store_error: Option<String>,
    pub depth: Depth,
    pub choice: FamilyChoice,
    pub selected: Option<(Kind, String)>,
    pub results: HashMap<IpAddr, Stats>,
    pub scan: Option<Scan>,
    /// Addresses in the running (or last) scan.
    pub total: usize,
    /// Changes with every test or clear, so old row positions are forgotten.
    pub generation: u32,
    pub link: Option<Link>,
    /// The "Without DNS" and "Current DNS" entries for the present connection.
    live: Vec<Provider>,
    pub adding: bool,
    pub form: CustomForm,
    /// Name awaiting a second click before it is removed.
    pub confirm_remove: Option<String>,
}

impl ScannerState {
    pub fn new(store: Store) -> Self {
        Self {
            providers: store.providers,
            store_error: store.error,
            depth: Depth::Standard,
            choice: FamilyChoice::V4,
            selected: None,
            results: HashMap::new(),
            scan: None,
            total: 0,
            generation: 0,
            link: None,
            live: Vec::new(),
            adding: false,
            form: CustomForm::default(),
            confirm_remove: None,
        }
    }

    /// Every distinct address in the list.
    pub fn targets(&self) -> Vec<IpAddr> {
        let mut seen = HashSet::new();
        self.providers
            .iter()
            .flat_map(|p| {
                p.addresses(FamilyChoice::V4)
                    .chain(p.addresses(FamilyChoice::V6))
            })
            .filter(|ip| seen.insert(*ip))
            .collect()
    }

    fn entries(&self) -> impl Iterator<Item = &Provider> {
        self.live.iter().chain(&self.providers)
    }

    pub fn tested(&self) -> bool {
        !self.results.is_empty()
    }

    fn finished(&self) -> bool {
        self.scan.is_none() && self.tested()
    }

    /// Display order: best first once a test has finished. The list keeps its
    /// order during a test so rows don't jump under the pointer.
    pub fn ranked(&self, choice: FamilyChoice) -> Vec<&Provider> {
        let mut list: Vec<&Provider> = self.entries().collect();
        if self.finished() {
            let score = |p: &Provider| p.score(choice, &self.results).unwrap_or(0.0);
            list.sort_by(|a, b| score(b).total_cmp(&score(a)));
        }
        list
    }

    pub fn best(&self) -> Option<&Provider> {
        let first = *self.ranked(self.choice).first()?;
        let answered = first.score(self.choice, &self.results).is_some();
        (self.finished() && answered).then_some(first)
    }

    pub fn selected(&self) -> Option<&Provider> {
        self.entries().find(|p| self.is_selected(p))
    }

    /// Kind and name together: an update may add a built-in entry with the
    /// same name as one the user already has.
    pub fn is_selected(&self, provider: &Provider) -> bool {
        self.selected
            .as_ref()
            .is_some_and(|(kind, name)| *kind == provider.kind && *name == provider.name)
    }

    pub fn best_is_selected(&self) -> bool {
        self.best().is_some_and(|best| self.is_selected(best))
    }

    /// None when nothing is selected or it is already in effect.
    pub fn plan(&self) -> Option<Plan> {
        let provider = self.selected()?;
        let link = self.link.as_ref()?;
        let families = provider.effective(self.choice)?.families();
        match provider.kind {
            Kind::Current => None,
            Kind::Automatic => {
                let manual = |family: &&IpFamily| match family {
                    IpFamily::V4 => !link.manual.v4.is_empty(),
                    IpFamily::V6 => !link.manual.v6.is_empty(),
                };
                let reset: Vec<IpFamily> = families.iter().filter(manual).copied().collect();
                (!reset.is_empty()).then_some(Plan::Reset(reset))
            }
            Kind::Builtin | Kind::Own => {
                let configs: Vec<DnsConfig> = families
                    .iter()
                    .filter_map(|f| provider.config(*f))
                    .collect();
                (!configs.is_empty()).then_some(Plan::Set(configs))
            }
        }
    }

    /// True when answers arrive too fast to have come from the listed servers.
    pub fn looks_intercepted(&self) -> bool {
        let mut answered = 0;
        let mut local = 0;
        for provider in &self.providers {
            for ip in provider.addresses(FamilyChoice::V4) {
                if let Some(stats) = self.results.get(&ip).filter(|s| s.received > 0) {
                    answered += 1;
                    local += usize::from(stats.average_ms < LOCAL_REPLY_MS);
                }
            }
        }
        answered > 0 && local * 2 > answered
    }

    pub fn toggle(&mut self, provider: &Provider) {
        let next = (!self.is_selected(provider)).then(|| (provider.kind, provider.name.clone()));
        self.selected = next;
        self.confirm_remove = None;
    }

    pub fn select_best(&mut self) {
        if let Some(best) = self.best().map(|p| (p.kind, p.name.clone())) {
            self.selected = Some(best);
        }
    }

    pub fn clear_results(&mut self) {
        self.results.clear();
        self.total = 0;
        self.generation += 1;
    }

    /// Rebuilds the two entries that describe the connection itself.
    pub(super) fn set_link(&mut self, link: Option<Link>) {
        self.live.clear();
        if let Some(link) = &link {
            if !link.automatic.is_empty() {
                let servers = link.automatic.iter().copied();
                let without = Provider::live(WITHOUT_DNS, Kind::Automatic, servers);
                self.live.push(without);
            }
            if link.manual.is_custom() {
                let manual = link.manual.v4.iter().chain(&link.manual.v6);
                let servers = manual.filter_map(|s| s.parse().ok());
                let current = Provider::live(CURRENT_DNS, Kind::Current, servers);
                self.live.push(current);
            }
        }
        self.link = link;
        if self.selected().is_none() {
            self.selected = None;
        }
    }

    /// Re-ranks for the new family. Only an automatic "best" selection follows
    /// the new ranking; a hand-picked or empty selection is left alone.
    pub fn set_choice(&mut self, choice: FamilyChoice) {
        let follow = self.best_is_selected();
        self.choice = choice;
        if follow {
            self.select_best();
        }
    }

    /// Takes new events; returns true when the scan has just ended.
    pub(super) fn poll(&mut self) -> bool {
        loop {
            let Some(scan) = &self.scan else { return false };
            match scan.events.try_recv() {
                Ok(Event::Started { link, total }) => {
                    self.total = total;
                    self.set_link(link);
                }
                Ok(Event::Result(ip, stats)) => {
                    self.results.insert(ip, stats);
                }
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        self.finish();
        true
    }

    pub(super) fn finish(&mut self) {
        self.scan = None;
        self.select_best();
    }

    pub(super) fn add(&mut self) -> Result<(), InvalidProvider> {
        let [ipv4, ipv6] = &self.form.inputs;
        let provider = Provider::custom(&self.form.name, ipv4, ipv6)?;
        let fail = |message| InvalidProvider {
            family: None,
            message,
        };
        let taken = [WITHOUT_DNS, CURRENT_DNS]
            .into_iter()
            .chain(self.providers.iter().map(|p| p.name.as_str()))
            .any(|name| same_name(name, &provider.name));
        if taken {
            return Err(fail("A DNS with this name already exists.".into()));
        }
        if let Some(error) = &self.store_error {
            return Err(fail(error.clone()));
        }
        let mut list = self.providers.clone();
        list.push(provider.clone());
        store::save(&list).map_err(fail)?;
        self.providers = list;
        self.selected = Some((Kind::Own, provider.name));
        self.form = CustomForm::default();
        self.adding = false;
        Ok(())
    }

    pub(super) fn remove(&mut self, name: &str) -> Result<(), String> {
        if let Some(error) = &self.store_error {
            return Err(error.clone());
        }
        let mut list = self.providers.clone();
        list.retain(|p| p.kind != Kind::Own || p.name != name);
        store::save(&list)?;
        self.providers = list;
        self.selected = None;
        Ok(())
    }
}
