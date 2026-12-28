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
}
