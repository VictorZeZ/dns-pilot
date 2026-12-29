//! Scanner page state: the list, the test results and the add form.
use super::finder_scan::Candidate;
use super::scan::{Event, Scan};
use super::store::{self, Store};
use crate::domain::{
    Depth, DnsConfig, DnsStatus, FamilyChoice, InvalidProvider, IpFamily, Kind, Link, Provider,
    Stats, same_name,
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
    /// The name of the entry being changed; None while adding.
    pub editing: Option<String>,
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

    /// Every entry with an IPv4 server, for the finder to try.
    pub(super) fn candidates(&self) -> Vec<(Kind, Candidate)> {
        self.entries()
            .filter_map(|p| {
                let servers: Vec<IpAddr> = p.addresses(FamilyChoice::V4).collect();
                let name = p.name.clone();
                (!servers.is_empty()).then_some((p.kind, Candidate { name, servers }))
            })
            .collect()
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
        let families = provider.effective(self.choice)?.families();
        self.plan_for(provider, families)
    }

    /// The plan for one entry's IPv4 servers, which is what the finder tests.
    pub(super) fn plan_v4(&self, kind: Kind, name: &str) -> Option<Plan> {
        let provider = self.entries().find(|p| p.kind == kind && p.name == name)?;
        self.plan_for(provider, &[IpFamily::V4])
    }

    fn plan_for(&self, provider: &Provider, families: &[IpFamily]) -> Option<Plan> {
        let link = self.link.as_ref()?;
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
                let changes = configs.iter().any(|c| !in_effect(c, &link.manual));
                changes.then_some(Plan::Set(configs))
            }
        }
    }

    /// True when setting the selection would leave IPv6 lookups elsewhere.
    pub fn leaves_ipv6(&self) -> bool {
        let (Some(provider), Some(link)) = (self.selected(), self.link.as_ref()) else {
            return false;
        };
        matches!(provider.kind, Kind::Builtin | Kind::Own)
            && provider.effective(self.choice) == Some(FamilyChoice::V4)
            && (!link.manual.v6.is_empty() || link.automatic.iter().any(IpAddr::is_ipv6))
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

    /// Fills the form with one of the user's entries.
    pub(super) fn edit(&mut self, name: &str) {
        let Some(provider) = self
            .providers
            .iter()
            .find(|p| p.kind == Kind::Own && p.name == name)
        else {
            return;
        };
        let pair = |list: &[String]| [0, 1].map(|i| list.get(i).cloned().unwrap_or_default());
        self.form = CustomForm {
            name: provider.name.clone(),
            inputs: [pair(&provider.ipv4), pair(&provider.ipv6)],
            error: None,
            editing: Some(provider.name.clone()),
        };
        self.adding = true;
        self.confirm_remove = None;
    }

    /// Closes the form. A half-typed new entry is kept for next time.
    pub fn cancel_form(&mut self) {
        self.adding = false;
        if self.form.editing.is_some() {
            self.form = CustomForm::default();
        }
    }

    /// The list with the new or changed entry in it.
    fn with_entry(&self, provider: Provider) -> Result<Vec<Provider>, InvalidProvider> {
        let replaced = self.form.editing.as_deref().and_then(|name| {
            self.providers
                .iter()
                .position(|p| p.kind == Kind::Own && p.name == name)
        });
        let others = self.providers.iter().enumerate();
        let taken = [WITHOUT_DNS, CURRENT_DNS]
            .into_iter()
            .chain(
                others
                    .filter(|(i, _)| Some(*i) != replaced)
                    .map(|(_, p)| p.name.as_str()),
            )
            .any(|name| same_name(name, &provider.name));
        if taken {
            return Err(InvalidProvider {
                family: None,
                message: "A DNS with this name already exists.".into(),
            });
        }
        let mut list = self.providers.clone();
        match replaced {
            Some(i) => list[i] = provider,
            None => list.push(provider),
        }
        Ok(list)
    }

    pub(super) fn add(&mut self) -> Result<(), InvalidProvider> {
        let [ipv4, ipv6] = &self.form.inputs;
        let provider = Provider::custom(&self.form.name, ipv4, ipv6)?;
        let name = provider.name.clone();
        let list = self.with_entry(provider)?;
        let fail = |message| InvalidProvider {
            family: None,
            message,
        };
        if let Some(error) = &self.store_error {
            return Err(fail(error.clone()));
        }
        store::save(&list).map_err(fail)?;
        self.providers = list;
        self.selected = Some((Kind::Own, name));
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

/// Whether exactly these servers are already set by hand.
fn in_effect(config: &DnsConfig, manual: &DnsStatus) -> bool {
    let is_v4 = config.servers.first().is_some_and(IpAddr::is_ipv4);
    let set = if is_v4 { &manual.v4 } else { &manual.v6 };
    let parsed = set.iter().filter_map(|s| s.parse::<IpAddr>().ok());
    parsed.eq(config.servers.iter().copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(name: &str, v4: &str) -> Provider {
        let v4 = [v4.to_owned(), String::new()];
        Provider::custom(name, &v4, &Default::default()).unwrap()
    }

    fn state(manual: &str) -> ScannerState {
        let mut state = ScannerState::new(Store {
            providers: vec![own("a", "1.1.1.1"), own("b", "8.8.8.8")],
            error: None,
        });
        state.set_link(Some(Link {
            manual: DnsStatus {
                v4: vec![manual.to_owned()],
                v6: Vec::new(),
            },
            automatic: vec!["fe80::1".parse().unwrap()],
            ..Link::default()
        }));
        state.selected = Some((Kind::Own, "a".into()));
        state
    }

    #[test]
    fn plans_only_real_changes() {
        assert!(state("1.1.1.1").plan().is_none());
        assert!(matches!(state("9.9.9.9").plan(), Some(Plan::Set(_))));
        assert!(state("9.9.9.9").leaves_ipv6());
    }

    #[test]
    fn editing_replaces_the_entry_and_keeps_names_unique() {
        let mut state = state("9.9.9.9");
        state.edit("a");
        let list = state.with_entry(own("A", "1.0.0.1")).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "A");
        assert!(state.with_entry(own("b", "1.0.0.1")).is_err());
        state.cancel_form();
        assert!(state.form.name.is_empty());
    }

    #[test]
    fn ranks_answering_servers_first() {
        let mut state = state("9.9.9.9");
        let stats = Stats::from_samples(&[Some(20.0)]);
        state.results.insert("8.8.8.8".parse().unwrap(), stats);
        assert_eq!(state.best().map(|p| p.name.as_str()), Some("b"));
    }
}
