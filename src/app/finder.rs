//! Finder tab state: the chosen games, the running search and its findings.
use super::finder_scan::{self, Candidate, Event, FinderScan};
use crate::domain::{
    FamilyChoice, GAMES, HostCheck, HostResult, Profile, Provider, Report, Standing, Stats, judge,
    parse_profiles, rank, toggle_game,
};
use crate::platform::DnsBackend;
use eframe::egui;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::mpsc::TryRecvError;

const PROFILES: &str = include_str!("../../assets/finder/profiles.json");

/// One searched game, with a report for each DNS.
pub struct GameFindings {
    pub profile: Profile,
    pub reports: Vec<Report>,
}

pub struct Findings {
    /// The DNS entries that were tested; reports and standings index this.
    pub dns: Vec<Provider>,
    pub games: Vec<GameFindings>,
    /// Best first.
    pub ranking: Vec<Standing>,
}

struct Search {
    scan: FinderScan,
    dns: Vec<Provider>,
    pings: HashMap<IpAddr, Stats>,
    profiles: Vec<Profile>,
    /// `results[dns][host]`, with the hosts of all profiles in a row.
    results: Vec<Vec<Option<HostResult>>>,
    done: usize,
    /// The DNS and host that reported last.
    latest: (usize, usize),
}

pub struct Finder {
    pub profiles: Vec<Profile>,
    pub selected: Vec<&'static str>,
    pub findings: Option<Findings>,
    /// The result picked in the list, by its index in the findings.
    pub chosen: Option<usize>,
    /// The results step is showing instead of the game picker.
    pub in_results: bool,
    /// What the current results are for.
    pub searched: Vec<&'static str>,
    pub error: Option<String>,
    search: Option<Search>,
}

impl Default for Finder {
    fn default() -> Self {
        // The embedded list is checked by a test, so this cannot fail in a release.
        let (profiles, error) = match parse_profiles(PROFILES) {
            Ok(profiles) => (profiles, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        Self {
            profiles,
            selected: Vec::new(),
            findings: None,
            chosen: None,
            in_results: false,
            searched: Vec::new(),
            error,
            search: None,
        }
    }
}

impl Finder {
    pub fn running(&self) -> bool {
        self.search.is_some()
    }

    /// Checks finished, from 0 to 1.
    pub fn progress(&self) -> f32 {
        self.search.as_ref().map_or(0.0, |s| {
            let total: usize = s.results.iter().map(Vec::len).sum();
            s.done as f32 / total.max(1) as f32
        })
    }

    /// What the running search is doing.
    pub fn activity(&self) -> Option<String> {
        let search = self.search.as_ref().filter(|s| s.done > 0)?;
        let total: usize = search.results.iter().map(Vec::len).sum();
        let (dns, host) = search.latest;
        let name = &search.dns.get(dns)?.name;
        let mut hosts = search.profiles.iter().flat_map(|p| &p.hosts);
        let host = &hosts.nth(host)?.host;
        Some(format!("{} of {total}: {name}, {host}", search.done))
    }

    pub fn supports(&self, game: &str) -> bool {
        self.profiles.iter().any(|p| p.game == game)
    }

    pub fn toggle(&mut self, game: &'static str) {
        if !self.running() && self.supports(game) {
            toggle_game(&mut self.selected, game);
            // Old findings would describe a different set of games.
            self.findings = None;
        }
    }

    pub(super) fn start(
        &mut self,
        ctx: egui::Context,
        backend: Arc<dyn DnsBackend>,
        dns: Vec<Provider>,
    ) {
        let profiles: Vec<Profile> = self
            .profiles
            .iter()
            .filter(|p| self.selected.contains(&p.game.as_str()))
            .cloned()
            .collect();
        let hosts: Vec<HostCheck> = profiles.iter().flat_map(|p| p.hosts.clone()).collect();
        if hosts.is_empty() || dns.is_empty() {
            return;
        }
        let results = vec![vec![None; hosts.len()]; dns.len()];
        let candidates = dns
            .iter()
            .map(|p| Candidate {
                servers: p.addresses(FamilyChoice::V4).collect(),
            })
            .collect();
        self.findings = None;
        self.chosen = None;
        self.error = None;
        self.in_results = true;
        self.searched = GAMES
            .iter()
            .map(|g| g.id)
            .filter(|id| self.selected.contains(id))
            .collect();
        self.search = Some(Search {
            scan: finder_scan::start(ctx, backend, hosts, candidates),
            dns,
            pings: HashMap::new(),
            profiles,
            results,
            done: 0,
            latest: (0, 0),
        });
    }

    /// Returns to the picker. Results are dropped, so old ones can never be
    /// taken for a new selection.
    pub fn back(&mut self) {
        self.search = None;
        self.findings = None;
        self.chosen = None;
        self.error = None;
        self.in_results = false;
    }

    /// The top result, when it opens at least one game.
    pub fn best(&self) -> Option<usize> {
        let first = self.findings.as_ref()?.ranking.first()?;
        (first.likely > 0).then_some(first.dns)
    }

    /// Takes new events; returns true when a search has just completed.
    pub(super) fn poll(&mut self) -> bool {
        loop {
            let Some(search) = &mut self.search else {
                return false;
            };
            match search.scan.events.try_recv() {
                Ok(Event::Started { total }) => {
                    crate::journal::add(format!("Running {total} host checks"));
                }
                Ok(Event::Measured(ip, stats)) => {
                    search.pings.insert(ip, stats);
                }
                Ok(Event::Checked {
                    candidate,
                    host,
                    result,
                }) => {
                    let slot = search.results.get_mut(candidate);
                    if let Some(slot) = slot.and_then(|row| row.get_mut(host)) {
                        *slot = Some(result);
                        search.done += 1;
                        search.latest = (candidate, host);
                    }
                }
                Ok(Event::Failed(message)) => {
                    crate::journal::add(format!("Error: {message}"));
                    self.error = Some(message);
                }
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        let Some(search) = self.search.take() else {
            return false;
        };
        self.findings = findings(search.dns, search.profiles, &search.results, &search.pings);
        if let Some(findings) = &self.findings {
            log(findings, &search.results);
        }
        if self.findings.is_none() && self.error.is_none() {
            self.error = Some("The search ended early. Try again.".into());
        }
        self.chosen = self.best();
        self.findings.is_some()
    }
}

/// One line per DNS with every host's answer, to copy from the activity log.
fn log(findings: &Findings, results: &[Vec<Option<HostResult>>]) {
    let hosts: Vec<&HostCheck> = findings
        .games
        .iter()
        .flat_map(|g| &g.profile.hosts)
        .collect();
    for standing in findings.ranking.iter().rev() {
        let (Some(Provider { name, .. }), Some(row)) =
            (findings.dns.get(standing.dns), results.get(standing.dns))
        else {
            continue;
        };
        let answers: Vec<String> = hosts
            .iter()
            .zip(row.iter().flatten())
            .map(|(h, result)| format!("{}={}", h.host, short(*result)))
            .collect();
        crate::journal::add(format!("{name}: {}", answers.join(" ")));
    }
}

fn short(result: HostResult) -> String {
    match result {
        HostResult::Failed(failure) => format!("{failure:?}"),
        HostResult::Reached { status, .. } => {
            status.map_or_else(|| "ok".to_owned(), |code| code.to_string())
        }
    }
}

/// None unless every check reported back.
fn findings(
    dns: Vec<Provider>,
    profiles: Vec<Profile>,
    results: &[Vec<Option<HostResult>>],
    pings: &HashMap<IpAddr, Stats>,
) -> Option<Findings> {
    let complete: Vec<Vec<HostResult>> = results
        .iter()
        .map(|row| row.iter().copied().collect::<Option<Vec<_>>>())
        .collect::<Option<_>>()?;
    let mut first = 0;
    let mut games = Vec::new();
    for profile in profiles {
        let end = first + profile.hosts.len();
        let part: Vec<Vec<HostResult>> = complete
            .iter()
            .map(|row| row.get(first..end).map(<[_]>::to_vec))
            .collect::<Option<_>>()?;
        games.push(GameFindings {
            reports: judge(&profile.hosts, &part),
            profile,
        });
        first = end;
    }
    let reports: Vec<Vec<Report>> = games.iter().map(|g| g.reports.clone()).collect();
    Some(Findings {
        ranking: rank(
            &reports,
            &dns.iter()
                .map(|p| p.measure(FamilyChoice::V4, pings))
                .collect::<Vec<_>>(),
        ),
        dns,
        games,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_profiles_are_valid() {
        assert!(!parse_profiles(PROFILES).unwrap().is_empty());
    }

    #[test]
    fn judges_only_a_complete_search() {
        let profiles = parse_profiles(PROFILES).unwrap();
        let hosts = profiles[0].hosts.len();
        let dns = vec![
            Provider::custom("a", &["1.1.1.1".into(), String::new()], &Default::default()).unwrap(),
        ];
        let results = vec![vec![None; hosts]];
        assert!(findings(dns, profiles, &results, &HashMap::new()).is_none());
    }
}
