//! Finder tab state: the chosen games, the running search and its findings.
use super::finder_scan::{self, Candidate, Event, FinderScan};
use crate::domain::{
    HostCheck, HostResult, Kind, Profile, Report, Standing, judge, parse_profiles, rank,
    toggle_game,
};
use crate::platform::DnsBackend;
use eframe::egui;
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
    pub dns: Vec<(Kind, String)>,
    pub games: Vec<GameFindings>,
    /// Best first.
    pub ranking: Vec<Standing>,
}

struct Search {
    scan: FinderScan,
    dns: Vec<(Kind, String)>,
    profiles: Vec<Profile>,
    /// `results[dns][host]`, with the hosts of all profiles in a row.
    results: Vec<Vec<Option<HostResult>>>,
    done: usize,
}

pub struct Finder {
    pub profiles: Vec<Profile>,
    pub selected: Vec<&'static str>,
    pub findings: Option<Findings>,
    /// The result whose details are shown.
    pub open: Option<usize>,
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
            open: None,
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
        candidates: Vec<(Kind, Candidate)>,
    ) {
        let profiles: Vec<Profile> = self
            .profiles
            .iter()
            .filter(|p| self.selected.contains(&p.game.as_str()))
            .cloned()
            .collect();
        let hosts: Vec<HostCheck> = profiles.iter().flat_map(|p| p.hosts.clone()).collect();
        if hosts.is_empty() || candidates.is_empty() {
            return;
        }
        let dns = candidates
            .iter()
            .map(|(kind, c)| (*kind, c.name.clone()))
            .collect();
        let results = vec![vec![None; hosts.len()]; candidates.len()];
        let candidates = candidates.into_iter().map(|(_, c)| c).collect();
        self.findings = None;
        self.open = None;
        self.error = None;
        self.search = Some(Search {
            scan: finder_scan::start(ctx, backend, hosts, candidates),
            dns,
            profiles,
            results,
            done: 0,
        });
    }

    /// A partial search cannot be judged fairly, so it is discarded.
    pub(super) fn stop(&mut self) {
        self.search = None;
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
                Ok(Event::Checked {
                    candidate,
                    host,
                    result,
                }) => {
                    let slot = search.results.get_mut(candidate);
                    if let Some(slot) = slot.and_then(|row| row.get_mut(host)) {
                        *slot = Some(result);
                        search.done += 1;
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
        self.findings = findings(search.dns, search.profiles, &search.results);
        if self.findings.is_none() && self.error.is_none() {
            self.error = Some("The search ended early. Try again.".into());
        }
        self.findings.is_some()
    }
}

/// None unless every check reported back.
fn findings(
    dns: Vec<(Kind, String)>,
    profiles: Vec<Profile>,
    results: &[Vec<Option<HostResult>>],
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
            reports: judge(&part),
            profile,
        });
        first = end;
    }
    let reports: Vec<Vec<Report>> = games.iter().map(|g| g.reports.clone()).collect();
    Some(Findings {
        ranking: rank(&reports),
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
        let dns = vec![(Kind::Builtin, "a".to_owned())];
        let results = vec![vec![None; hosts]];
        assert!(findings(dns, profiles, &results).is_none());
    }
}
