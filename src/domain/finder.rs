//! Game profiles: the hosts that must be reachable for a game to work.
use serde::Deserialize;
use std::collections::HashSet;
use std::net::IpAddr;

/// How far a host has to answer to count as reachable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckType {
    Tcp,
    /// TCP, then a TLS handshake.
    Tls,
    /// TLS, then an HTTP request.
    Https,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostCheck {
    /// Always a name: an address would bypass the DNS under test.
    pub host: String,
    pub port: u16,
    pub check: CheckType,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// Also names the icon, `assets/finder/<id>.svg`.
    pub id: String,
    pub name: String,
    pub region: String,
    pub hosts: Vec<HostCheck>,
}

impl Profile {
    fn validate(&self) -> Result<(), String> {
        let id = &self.id;
        let safe = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if id.is_empty() || !id.chars().all(safe) {
            return Err(format!("“{id}” is not a valid profile id."));
        }
        if self.name.trim().is_empty() || self.region.trim().is_empty() {
            return Err(format!("Profile “{id}” needs a name and a region."));
        }
        if self.hosts.is_empty() {
            return Err(format!("Profile “{id}” has no hosts."));
        }
        let mut seen = HashSet::new();
        for HostCheck { host, port, .. } in &self.hosts {
            if !is_host_name(host) || *port == 0 {
                return Err(format!(
                    "Profile “{id}” has an invalid host: {host}:{port}."
                ));
            }
            if !seen.insert((host.as_str(), *port)) {
                return Err(format!("Profile “{id}” lists {host}:{port} twice."));
            }
        }
        Ok(())
    }
}

/// A lowercase, fully qualified DNS name that is not an IP address.
fn is_host_name(host: &str) -> bool {
    let label = |l: &str| {
        (1..=63).contains(&l.len())
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    host.len() <= 253
        && host.contains('.')
        && host.parse::<IpAddr>().is_err()
        && host.split('.').all(label)
}

/// Reads a profile list, rejecting all of it if any entry is unusable.
pub fn parse_profiles(json: &str) -> Result<Vec<Profile>, String> {
    let profiles: Vec<Profile> =
        serde_json::from_str(json).map_err(|e| format!("The game list is damaged: {e}"))?;
    let mut ids = HashSet::new();
    for profile in &profiles {
        profile.validate()?;
        if !ids.insert(profile.id.as_str()) {
            return Err(format!("Profile id “{}” is used twice.", profile.id));
        }
    }
    Ok(profiles)
}

/// The step at which a host could not be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The DNS server did not answer.
    NoDnsReply,
    /// The DNS server refused the name or gave no public address.
    NoAddress,
    Connect,
    Tls,
    NoHttpReply,
}

/// What happened when one host was checked through one DNS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HostResult {
    Failed(Failure),
    Reached {
        /// Only for HTTPS checks.
        status: Option<u16>,
        ms: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Blocked,
    /// Every host answered; only playing the game can confirm it.
    Likely,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Unreachable(Failure),
    /// The server answered, but turned this connection away.
    Refused(u16),
}

/// How one DNS did for one game. Hosts are indexes into the profile.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub verdict: Verdict,
    pub problems: Vec<(usize, Problem)>,
    /// Hosts that answered 403 to every DNS, which may or may not be a block.
    pub unclear: Vec<usize>,
    /// Average time to answer, for ranking; None when nothing answered.
    pub average_ms: Option<f32>,
}

const FORBIDDEN: u16 = 403;
const LEGALLY_UNAVAILABLE: u16 = 451;

/// The status code from the start of an HTTP/1 response.
pub fn http_status(head: &[u8]) -> Option<u16> {
    let code = head.strip_prefix(b"HTTP/1.")?.get(2..5)?;
    let code = std::str::from_utf8(code).ok()?.parse().ok()?;
    (100..600).contains(&code).then_some(code)
}

/// Judges each DNS from `results[dns][host]`. They are judged together because
/// many servers answer 403 to a bare request: it only means a block when the
/// same host accepts the request through another DNS.
pub fn judge(results: &[Vec<HostResult>]) -> Vec<Report> {
    let accepted = |host: usize| {
        results.iter().any(|row| {
            matches!(
                row.get(host),
                Some(HostResult::Reached { status: Some(code), .. })
                    if ![FORBIDDEN, LEGALLY_UNAVAILABLE].contains(code)
            )
        })
    };
    results
        .iter()
        .map(|row| {
            let mut problems = Vec::new();
            let mut unclear = Vec::new();
            let mut times = Vec::new();
            for (host, result) in row.iter().enumerate() {
                match *result {
                    HostResult::Failed(failure) => {
                        problems.push((host, Problem::Unreachable(failure)));
                    }
                    HostResult::Reached { status, ms } => {
                        times.push(ms);
                        match status {
                            Some(LEGALLY_UNAVAILABLE) => {
                                problems.push((host, Problem::Refused(LEGALLY_UNAVAILABLE)));
                            }
                            Some(FORBIDDEN) if accepted(host) => {
                                problems.push((host, Problem::Refused(FORBIDDEN)));
                            }
                            Some(FORBIDDEN) => unclear.push(host),
                            _ => {}
                        }
                    }
                }
            }
            // Nothing checked is not a success.
            let verdict = if problems.is_empty() && !row.is_empty() {
                Verdict::Likely
            } else {
                Verdict::Blocked
            };
            let average_ms =
                (!times.is_empty()).then(|| times.iter().sum::<f32>() / times.len() as f32);
            Report {
                verdict,
                problems,
                unclear,
                average_ms,
            }
        })
        .collect()
}

/// Hosts that no tested DNS got through, so changing DNS among them is no help.
pub fn unfixable(reports: &[Report]) -> Vec<usize> {
    let Some((first, rest)) = reports.split_first() else {
        return Vec::new();
    };
    let fails = |report: &Report, host| report.problems.iter().any(|(h, _)| *h == host);
    first
        .problems
        .iter()
        .map(|(host, _)| *host)
        .filter(|host| rest.iter().all(|report| fails(report, *host)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILTIN: &str = include_str!("../../assets/finder/profiles.json");

    fn list(id: &str, host: &str, port: u16) -> String {
        format!(
            r#"[{{"id":"{id}","name":"Game","region":"EUW",
                "hosts":[{{"host":"{host}","port":{port},"check":"tls"}}]}}]"#
        )
    }

    #[test]
    fn builtin_profiles_are_valid() {
        let profiles = parse_profiles(BUILTIN).unwrap();
        assert!(profiles.iter().any(|p| p.id == "lol-euw"));
    }

    #[test]
    fn accepts_a_host_name() {
        let profiles = parse_profiles(&list("a", "auth.example.com", 443)).unwrap();
        assert_eq!(profiles[0].hosts[0].check, CheckType::Tls);
    }

    #[test]
    fn rejects_addresses_and_malformed_entries() {
        for host in [
            "1.1.1.1",
            "::1",
            "localhost",
            "a..com",
            "-a.com",
            "A.com",
            "a.com/x",
        ] {
            assert!(parse_profiles(&list("a", host, 443)).is_err(), "{host}");
        }
        assert!(parse_profiles(&list("a", "a.com", 0)).is_err());
        assert!(parse_profiles(&list("../a", "a.com", 443)).is_err());
        assert!(parse_profiles("{}").is_err());
    }

    #[test]
    fn rejects_duplicate_ids() {
        let one = list("a", "a.com", 443);
        let entry = one.trim_start_matches('[').trim_end_matches(']');
        assert!(parse_profiles(&format!("[{entry},{entry}]")).is_err());
    }

    fn reached(status: u16) -> HostResult {
        HostResult::Reached {
            status: Some(status),
            ms: 10.0,
        }
    }

    #[test]
    fn reads_the_http_status() {
        assert_eq!(http_status(b"HTTP/1.1 403"), Some(403));
        assert_eq!(http_status(b"HTTP/1.0 200 OK"), Some(200));
        assert_eq!(http_status(b"SSH-2.0-abcde"), None);
        assert_eq!(http_status(b"HTTP/1.1 4"), None);
    }

    #[test]
    fn a_403_blocks_only_when_another_dns_is_accepted() {
        let reports = judge(&[vec![reached(403)], vec![reached(404)]]);
        assert_eq!(reports[0].verdict, Verdict::Blocked);
        assert_eq!(reports[1].verdict, Verdict::Likely);
        let alone = judge(&[vec![reached(403)], vec![reached(403)]]);
        assert_eq!(alone[0].verdict, Verdict::Likely);
        assert_eq!(alone[0].unclear, [0]);
        assert_eq!(judge(&[vec![reached(451)]])[0].verdict, Verdict::Blocked);
    }

    #[test]
    fn reports_hosts_no_dns_can_fix() {
        let down = HostResult::Failed(Failure::Connect);
        let reports = judge(&[vec![down, down], vec![down, reached(200)]]);
        assert_eq!(unfixable(&reports), [0]);
        assert!(unfixable(&[]).is_empty());
        assert_eq!(judge(&[Vec::new()])[0].verdict, Verdict::Blocked);
    }
}
