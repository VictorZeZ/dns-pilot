use super::{DnsConfig, IpFamily, Quality, Stats};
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
    #[serde(skip)]
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Kind {
    /// An entry of the saved list.
    #[default]
    Listed,
    /// The connection with no DNS set by hand.
    Automatic,
    /// Whatever is set by hand right now.
    Current,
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
            kind: Kind::Listed,
        };
        if provider.ipv4.is_empty() && provider.ipv6.is_empty() {
            return Err(fail(None, "Enter at least one IPv4 or IPv6 address."));
        }
        Ok(provider)
    }

    /// A read-only entry describing the connection as it is.
    pub fn live(name: &str, kind: Kind, addresses: impl Iterator<Item = IpAddr>) -> Self {
        let (ipv4, ipv6): (Vec<IpAddr>, Vec<IpAddr>) = addresses.partition(IpAddr::is_ipv4);
        let texts = |list: Vec<IpAddr>| list.iter().take(2).map(IpAddr::to_string).collect();
        Self {
            name: name.to_owned(),
            ipv4: texts(ipv4),
            ipv6: texts(ipv6),
            builtin: false,
            kind,
        }
    }

    /// Added by the user, so it can be removed.
    pub fn is_own(&self) -> bool {
        self.kind == Kind::Listed && !self.builtin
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
        // Going back to automatic works for any family.
        if self.kind == Kind::Automatic {
            return Some(preferred);
        }
        std::iter::once(preferred)
            .chain(FamilyChoice::ALL)
            .find(|c| self.supports(*c))
    }

    /// Ping and loss for the chosen family, with the preferred server weighted
    /// above the alternate. None until there is something to report.
    pub fn measure(
        &self,
        choice: FamilyChoice,
        results: &HashMap<IpAddr, Stats>,
    ) -> Option<Quality> {
        if !self.supports(choice) {
            return None;
        }
        let mut families = Vec::new();
        for family in choice.families() {
            let servers = self.config(*family)?.servers;
            let weights = [PREFERRED_WEIGHT, 1.0 - PREFERRED_WEIGHT];
            let parts = servers.iter().zip(weights).filter_map(|(ip, weight)| {
                results.get(ip).map(|stats| (weight, Quality::from(stats)))
            });
            families.extend(combine(parts));
        }
        combine(families.into_iter().map(|q| (1.0, q)))
    }

    /// Higher is better; None if nothing answered or the family is missing.
    pub fn score(&self, choice: FamilyChoice, results: &HashMap<IpAddr, Stats>) -> Option<f32> {
        let score = self.measure(choice, results)?.score();
        (score > 0.0).then_some(score)
    }
}

/// Weighted mean; ping only counts the parts that answered.
fn combine(parts: impl Iterator<Item = (f32, Quality)>) -> Option<Quality> {
    let (mut weight, mut loss, mut ping, mut answered) = (0.0, 0.0, 0.0, 0.0);
    for (w, quality) in parts {
        weight += w;
        loss += w * quality.loss_percent;
        if let Some(ms) = quality.ping_ms {
            ping += w * ms;
            answered += w;
        }
    }
    (weight > 0.0).then(|| Quality {
        ping_ms: (answered > 0.0).then(|| ping / answered),
        loss_percent: loss / weight,
    })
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
}
