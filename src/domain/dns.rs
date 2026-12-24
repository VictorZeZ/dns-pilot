use std::net::IpAddr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpFamily {
    V4,
    V6,
}

impl IpFamily {
    pub fn label(self) -> &'static str {
        match self {
            Self::V4 => "IPv4",
            Self::V6 => "IPv6",
        }
    }

    pub fn example(self) -> (&'static str, &'static str) {
        match self {
            Self::V4 => ("1.1.1.1", "1.0.0.1"),
            Self::V6 => ("2606:4700:4700::1111", "2606:4700:4700::1001"),
        }
    }
}

/// A validated list of DNS servers that all belong to one IP family.
#[derive(Debug, Clone, PartialEq)]
pub struct DnsConfig {
    pub servers: Vec<IpAddr>,
}

impl DnsConfig {
    pub fn parse(family: IpFamily, primary: &str, secondary: &str) -> Result<Self, String> {
        if primary.trim().is_empty() {
            return Err("Enter a preferred DNS server.".into());
        }
        let mut servers = Vec::new();
        for text in [primary, secondary].map(str::trim) {
            if text.is_empty() {
                continue;
            }
            let ip: IpAddr = text
                .parse()
                .map_err(|_| format!("“{text}” is not a valid IP address."))?;
            if ip.is_ipv4() != (family == IpFamily::V4) || ip.is_unspecified() {
                return Err(format!(
                    "“{text}” is not a usable {} address.",
                    family.label()
                ));
            }
            servers.push(ip);
        }
        Ok(Self { servers })
    }
}

/// Manually configured servers on an adapter. Empty means automatic (DHCP).
#[derive(Debug, Clone, Default)]
pub struct DnsStatus {
    pub v4: Vec<String>,
    pub v6: Vec<String>,
}

impl DnsStatus {
    pub fn is_custom(&self) -> bool {
        !self.v4.is_empty() || !self.v6.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_matching_family() {
        let config = DnsConfig::parse(IpFamily::V4, " 1.1.1.1 ", "").unwrap();
        assert_eq!(config.servers.len(), 1);
    }

    #[test]
    fn rejects_wrong_family_and_missing_primary() {
        assert!(DnsConfig::parse(IpFamily::V6, "1.1.1.1", "").is_err());
        assert!(DnsConfig::parse(IpFamily::V4, "", "1.1.1.1").is_err());
    }
}
