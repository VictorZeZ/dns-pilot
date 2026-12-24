use super::{DnsConfig, IpFamily, Stats};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::IpAddr;

/// The preferred server matters more than the alternate Windows rarely uses.
const PREFERRED_WEIGHT: f32 = 0.7;

/// A named DNS service: up to two addresses (preferred, alternate) per family.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Provider {
    pub name: String,
    #[serde(default)]
    pub ipv4: Vec<String>,
    #[serde(default)]
    pub ipv6: Vec<String>,
    /// Shipped with the app, so updates may replace it. Anything else in the
    /// file is the user's and is never touched.
    #[serde(default)]
    pub builtin: bool,
}

/// Which families to test the ranking by, and to set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FamilyChoice {
    V4,
    V6,
    Both,
}

impl FamilyChoice {
    pub const ALL: [Self; 3] = [Self::V4, Self::V6, Self::Both];

    pub fn label(self) -> &'static str {
        match self {
            Self::V4 => IpFamily::V4.label(),
            Self::V6 => IpFamily::V6.label(),
            Self::Both => "Both",
        }
    }

    pub fn families(self) -> &'static [IpFamily] {
        match self {
            Self::V4 => &[IpFamily::V4],
            Self::V6 => &[IpFamily::V6],
            Self::Both => &[IpFamily::V4, IpFamily::V6],
        }
    }
}

/// Why a user-entered provider was rejected; `family` locates the faulty fields.
#[derive(Debug, PartialEq)]
pub struct InvalidProvider {
    pub family: Option<IpFamily>,
    pub message: String,
}

impl Provider {
    /// A name and at least one preferred address are required. An alternate
    /// needs a preferred address of the same family.
    pub fn custom(
        name: &str,
        ipv4: &[String; 2],
        ipv6: &[String; 2],
    ) -> Result<Self, InvalidProvider> {
        let fail = |family, message: &str| InvalidProvider {
            family,
            message: message.to_owned(),
        };
        let name = name.trim();
        if name.is_empty() {
            return Err(fail(None, "Enter a name."));
        }
        let parse = |family, [first, second]: &[String; 2]| {
            if first.trim().is_empty() && second.trim().is_empty() {
                return Ok(Vec::new());
            }
            DnsConfig::parse(family, first, second)
                .map(|c| c.servers.iter().map(IpAddr::to_string).collect())
                .map_err(|message| fail(Some(family), &message))
        };
        let provider = Self {
            name: name.to_owned(),
            ipv4: parse(IpFamily::V4, ipv4)?,
            ipv6: parse(IpFamily::V6, ipv6)?,
            builtin: false,
        };
        if provider.ipv4.is_empty() && provider.ipv6.is_empty() {
            return Err(fail(None, "Enter at least one IPv4 or IPv6 address."));
        }
        Ok(provider)
    }

    fn texts(&self, family: IpFamily) -> &[String] {
        match family {
            IpFamily::V4 => &self.ipv4,
            IpFamily::V6 => &self.ipv6,
        }
    }

    /// None when the family is missing or the file holds an invalid address.
    pub fn config(&self, family: IpFamily) -> Option<DnsConfig> {
        let texts = self.texts(family);
        let second = texts.get(1).map_or("", String::as_str);
        DnsConfig::parse(family, texts.first()?, second).ok()
    }

    pub fn addresses(&self, choice: FamilyChoice) -> impl Iterator<Item = IpAddr> {
        let configs = choice.families().iter().filter_map(|f| self.config(*f));
        configs.flat_map(|c| c.servers)
    }

    pub fn supports(&self, choice: FamilyChoice) -> bool {
        choice.families().iter().all(|f| self.config(*f).is_some())
    }

    /// The preferred choice if this provider has it, else the first it does have.
    pub fn effective(&self, preferred: FamilyChoice) -> Option<FamilyChoice> {
        std::iter::once(preferred)
            .chain(FamilyChoice::ALL)
            .find(|c| self.supports(*c))
    }

    /// Higher is better; None if nothing answered or the family is missing.
    pub fn score(&self, choice: FamilyChoice, results: &HashMap<IpAddr, Stats>) -> Option<f32> {
        if !self.supports(choice) {
            return None;
        }
        let family_score = |family: &IpFamily| {
            let servers = self.config(*family)?.servers;
            let of = |ip: &IpAddr| results.get(ip).map_or(0.0, Stats::score);
            let first = of(servers.first()?);
            Some(servers.get(1).map_or(first, |second| {
                first * PREFERRED_WEIGHT + of(second) * (1.0 - PREFERRED_WEIGHT)
            }))
        };
        let scores: Vec<f32> = choice.families().iter().filter_map(family_score).collect();
        let score = scores.iter().sum::<f32>() / scores.len() as f32;
        (score > 0.0).then_some(score)
    }
}

/// Fresh built-ins plus the user's own entries, so updates can add, correct and
/// retire providers without losing anything the user added.
pub fn merge(builtin: Vec<Provider>, saved: Vec<Provider>) -> Vec<Provider> {
    let own: Vec<Provider> = saved.into_iter().filter(|s| !s.builtin).collect();
    let mut list: Vec<Provider> = builtin
        .into_iter()
        .filter(|b| !own.iter().any(|o| same_name(&o.name, &b.name)))
        .map(|b| Provider { builtin: true, ..b })
        .collect();
    list.extend(own);
    list
}

pub fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(a: &str, b: &str) -> [String; 2] {
        [a.into(), b.into()]
    }

    fn named(name: &str, v4: &str) -> Provider {
        Provider::custom(name, &pair(v4, ""), &pair("", "")).unwrap()
    }

    fn shipped(name: &str, v4: &str) -> Provider {
        Provider {
            builtin: true,
            ..named(name, v4)
        }
    }

    #[test]
    fn custom_needs_name_and_a_preferred_address() {
        let none = pair("", "");
        assert!(Provider::custom(" ", &pair("1.1.1.1", ""), &none).is_err());
        assert!(Provider::custom("a", &none, &none).is_err());
        assert!(Provider::custom("a", &pair("", "1.1.1.1"), &none).is_err());
        assert!(Provider::custom("a", &none, &pair("::1", "")).is_ok());
    }

    #[test]
    fn falls_back_to_an_available_family() {
        let v4_only = named("a", "1.1.1.1");
        assert_eq!(
            v4_only.effective(FamilyChoice::Both),
            Some(FamilyChoice::V4)
        );
        assert!(!v4_only.supports(FamilyChoice::V6));
    }

    #[test]
    fn merge_keeps_user_entries_and_refreshes_builtins() {
        let saved = vec![
            shipped("Google", "8.8.4.4"),
            shipped("Retired", "4.4.4.4"),
            named("Mine", "9.9.9.9"),
        ];
        let list = merge(vec![named("Google", "8.8.8.8")], saved);
        let expected = vec![shipped("Google", "8.8.8.8"), named("Mine", "9.9.9.9")];
        assert_eq!(list, expected);
    }

    #[test]
    fn reliable_beats_fast_but_lossy() {
        let stats = |ms, received| Stats {
            sent: 10,
            received,
            average_ms: ms,
            jitter_ms: 0.0,
        };
        assert!(stats(40.0, 10).score() > stats(20.0, 9).score());
        assert_eq!(stats(0.0, 0).score(), 0.0);
    }
}
