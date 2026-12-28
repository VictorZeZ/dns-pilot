//! Pure parts of the scanner: DNS packets, timing statistics and scoring.
use std::net::Ipv4Addr;
use std::time::Duration;

/// Popular names are cached by resolvers, so timing reflects the path to them.
const HOSTS: [&str; 4] = [
    "google.com",
    "cloudflare.com",
    "wikipedia.org",
    "microsoft.com",
];
/// Addresses probed at once; more would let the probes slow each other down.
pub const PARALLEL: usize = 16;
/// Typical round trip plus pause, allowing for some timeouts.
const TYPICAL_PROBE_SECS: f32 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    Quick,
    Standard,
    Deep,
}

impl Depth {
    pub const ALL: [Self; 3] = [Self::Quick, Self::Standard, Self::Deep];

    pub fn label(self) -> &'static str {
        match self {
            Self::Quick => "Quick",
            Self::Standard => "Standard",
            Self::Deep => "Deep",
        }
    }

    pub fn samples(self) -> u32 {
        match self {
            Self::Quick => 4,
            Self::Standard => 10,
            Self::Deep => 30,
        }
    }

    pub fn timeout(self) -> Duration {
        Duration::from_millis(match self {
            Self::Quick => 1000,
            Self::Standard => 1500,
            Self::Deep => 2000,
        })
    }

    pub fn estimate(self, addresses: usize) -> String {
        let rounds = addresses.div_ceil(PARALLEL) as f32;
        let secs = rounds * self.samples() as f32 * TYPICAL_PROBE_SECS;
        if secs < 60.0 {
            format!("~{} s", ((secs / 5.0).ceil() * 5.0).max(5.0))
        } else {
            format!("~{} min", (secs / 60.0).ceil())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub sent: u32,
    pub received: u32,
    pub average_ms: f32,
}

impl Stats {
    /// `None` is a lost probe.
    pub fn from_samples(samples: &[Option<f32>]) -> Self {
        let times: Vec<f32> = samples.iter().copied().flatten().collect();
        let average_ms = times.iter().sum::<f32>() / times.len().max(1) as f32;
        Self {
            sent: samples.len() as u32,
            received: times.len() as u32,
            average_ms,
        }
    }

    pub fn loss_percent(&self) -> f32 {
        if self.sent == 0 {
            return 0.0;
        }
        (self.sent - self.received) as f32 * 100.0 / self.sent as f32
    }
}

/// The scanner's query for one of the popular names.
pub fn dns_query(id: u16, sample: u32) -> Vec<u8> {
    a_query(id, HOSTS[sample as usize % HOSTS.len()])
}

/// A recursive A-record query for an already validated host name.
pub fn a_query(id: u16, host: &str) -> Vec<u8> {
    let mut packet = id.to_be_bytes().to_vec();
    // Flags: recursion desired. Counts: one question, nothing else.
    packet.extend([1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in host.split('.') {
        packet.push(label.len() as u8);
        packet.extend(label.bytes());
    }
    // Root label, type A, class IN.
    packet.extend([0, 0, 1, 0, 1]);
    packet
}

/// True for a successful response to this id that holds a public address.
/// Empty replies and the private addresses of poisoned answers do not count.
pub fn is_dns_answer(id: u16, reply: &[u8]) -> bool {
    public_addresses(id, reply).is_some_and(|list| !list.is_empty())
}

/// The public addresses in a response to this id. Empty when the server
/// refused or poisoned the answer; None when this is not a complete response.
pub fn public_addresses(id: u16, reply: &[u8]) -> Option<Vec<Ipv4Addr>> {
    let [high, low, flags, code, ..] = reply else {
        return None;
    };
    if u16::from_be_bytes([*high, *low]) != id || flags & 0x80 == 0 {
        return None;
    }
    if code & 0x0F != 0 {
        return Some(Vec::new());
    }
    read_addresses(reply)
}

fn word(packet: &[u8], at: usize) -> Option<u16> {
    let bytes = packet.get(at..at + 2)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

/// The position after the name that starts at `at`.
fn skip_name(packet: &[u8], mut at: usize) -> Option<usize> {
    loop {
        match *packet.get(at)? {
            0 => return Some(at + 1),
            // A compression pointer always ends a name.
            length if length & 0xC0 == 0xC0 => return Some(at + 2),
            length => at += 1 + usize::from(length),
        }
    }
}

/// None when the packet is cut short.
fn read_addresses(packet: &[u8]) -> Option<Vec<Ipv4Addr>> {
    let mut found = Vec::new();
    let mut at = 12;
    for _ in 0..word(packet, 4)? {
        at = skip_name(packet, at)? + 4;
    }
    for _ in 0..word(packet, 6)? {
        at = skip_name(packet, at)?;
        let length = usize::from(word(packet, at + 8)?);
        let data = packet.get(at + 10..at + 10 + length)?;
        if word(packet, at)? == 1
            && let Ok(octets) = <[u8; 4]>::try_from(data)
            && is_public(Ipv4Addr::from(octets))
        {
            found.push(Ipv4Addr::from(octets));
        }
        at += 10 + length;
    }
    Some(found)
}

fn is_public(ip: Ipv4Addr) -> bool {
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.octets()[0] == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarises_loss_and_latency() {
        let stats = Stats::from_samples(&[Some(10.0), None, Some(30.0), Some(20.0)]);
        assert_eq!(stats.loss_percent(), 25.0);
        assert_eq!(stats.average_ms, 20.0);
    }

    fn reply(code: u8, address: Option<[u8; 4]>) -> Vec<u8> {
        let mut packet = dns_query(7, 0);
        packet[2] = 0x81;
        packet[3] = code;
        if let Some(address) = address {
            packet[7] = 1;
            // Pointer to the question name, type A, class IN, TTL, length.
            packet.extend([0xC0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
            packet.extend(address);
        }
        packet
    }

    #[test]
    fn accepts_only_a_matching_reply_with_a_public_address() {
        let good = reply(0x80, Some([142, 250, 1, 1]));
        assert!(is_dns_answer(7, &good));
        assert!(!is_dns_answer(8, &good));
        assert!(!is_dns_answer(7, &good[..good.len() - 1]));
        assert!(!is_dns_answer(7, &reply(0x85, Some([142, 250, 1, 1]))));
        assert!(!is_dns_answer(7, &reply(0x80, Some([10, 10, 34, 36]))));
        assert!(!is_dns_answer(7, &reply(0x80, None)));
        assert!(!is_dns_answer(7, &dns_query(7, 0)));
        assert!(!is_dns_answer(7, &[0]));
    }
}
