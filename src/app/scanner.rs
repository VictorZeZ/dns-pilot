//! Scanner page state: the list, the test results and the add form.
use super::scan::Scan;
use super::store::{self, Store};
use crate::domain::{Depth, DnsConfig, FamilyChoice, InvalidProvider, Provider, Stats, same_name};
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::mpsc::TryRecvError;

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
    pub selected: Option<String>,
    pub results: HashMap<IpAddr, Stats>,
    pub scan: Option<Scan>,
    /// Addresses in the running (or last) scan.
    pub total: usize,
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

    pub fn finished(&self) -> bool {
        self.scan.is_none() && !self.results.is_empty()
    }

    /// Indices in display order: best first once a test has finished. The list
    /// keeps its order during a test so rows don't jump under the pointer.
    pub fn ranked(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.providers.len()).collect();
        if self.finished() {
            let score = |i: usize| {
                self.providers[i]
                    .score(self.choice, &self.results)
                    .unwrap_or(0.0)
            };
            order.sort_by(|a, b| score(*b).total_cmp(&score(*a)));
        }
        order
    }

    pub fn best(&self) -> Option<&Provider> {
        let first = &self.providers[*self.ranked().first()?];
        let answered = first.score(self.choice, &self.results).is_some();
        (self.finished() && answered).then_some(first)
    }

    pub fn selected(&self) -> Option<&Provider> {
        let name = self.selected.as_ref()?;
        self.providers.iter().find(|p| &p.name == name)
    }

    /// What "Set selected" would write.
    pub fn selected_configs(&self) -> Vec<DnsConfig> {
        let Some(provider) = self.selected() else {
            return Vec::new();
        };
        let families = provider.effective(self.choice).map(FamilyChoice::families);
        families
            .unwrap_or_default()
            .iter()
            .filter_map(|f| provider.config(*f))
            .collect()
    }

    pub fn select_best(&mut self) {
        if let Some(name) = self.best().map(|p| p.name.clone()) {
            self.selected = Some(name);
        }
    }

    /// Re-ranks for the new family. A provider the user picked by hand stays
    /// selected; only an automatic "best" selection follows the new ranking.
    pub fn set_choice(&mut self, choice: FamilyChoice) {
        let follow = match self.best() {
            Some(best) => self.selected.as_ref() == Some(&best.name),
            None => self.selected.is_none(),
        };
        self.choice = choice;
        if follow {
            self.select_best();
        }
    }

    /// Takes new results; returns true when the scan has just ended.
    pub(super) fn poll(&mut self) -> bool {
        let Some(scan) = &self.scan else { return false };
        loop {
            match scan.results.try_recv() {
                Ok((ip, stats)) => {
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
        if self
            .providers
            .iter()
            .any(|p| same_name(&p.name, &provider.name))
        {
            return Err(fail("A DNS with this name already exists.".into()));
        }
        if let Some(error) = &self.store_error {
            return Err(fail(error.clone()));
        }
        let mut list = self.providers.clone();
        list.push(provider.clone());
        store::save(&list).map_err(fail)?;
        self.providers = list;
        self.selected = Some(provider.name);
        self.form = CustomForm::default();
        self.adding = false;
        Ok(())
    }

    pub(super) fn remove(&mut self, name: &str) -> Result<(), String> {
        if let Some(error) = &self.store_error {
            return Err(error.clone());
        }
        let mut list = self.providers.clone();
        list.retain(|p| p.builtin || p.name != name);
        store::save(&list)?;
        self.providers = list;
        self.selected = None;
        Ok(())
    }
}
