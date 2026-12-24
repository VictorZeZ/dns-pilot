//! Pure parts of the scanner: DNS packets, timing statistics and scoring.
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
    /// Mean difference between consecutive replies.
    pub jitter_ms: f32,
}

impl Stats {
    /// `None` is a lost probe.
    pub fn from_samples(samples: &[Option<f32>]) -> Self {
        let times: Vec<f32> = samples.iter().copied().flatten().collect();
        let mean = |sum: f32, count: usize| if count == 0 { 0.0 } else { sum / count as f32 };
        let steps = times.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
        Self {
            sent: samples.len() as u32,
            received: times.len() as u32,
            average_ms: mean(times.iter().sum(), times.len()),
            jitter_ms: mean(steps, times.len().saturating_sub(1)),
        }
    }

    pub fn loss_percent(&self) -> f32 {
        if self.sent == 0 {
            return 0.0;
        }
        (self.sent - self.received) as f32 * 100.0 / self.sent as f32
    }

    /// Internal ranking value. Loss is raised to a power because a dropped
    /// lookup stalls a page far longer than a few extra milliseconds.
    pub fn score(&self) -> f32 {
        if self.received == 0 {
            return 0.0;
        }
        let delivered = 1.0 - self.loss_percent() / 100.0;
        delivered.powi(4) * 1000.0 / (50.0 + self.average_ms + self.jitter_ms / 2.0)
    }
}

/// A recursive A-record query.
pub fn dns_query(id: u16, sample: u32) -> Vec<u8> {
    let mut packet = id.to_be_bytes().to_vec();
    // Flags: recursion desired. Counts: one question, nothing else.
    packet.extend([1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in HOSTS[sample as usize % HOSTS.len()].split('.') {
        packet.push(label.len() as u8);
        packet.extend(label.bytes());
    }
    // Root label, type A, class IN.
    packet.extend([0, 0, 1, 0, 1]);
    packet
}

/// True for a successful response to the query with this id.
pub fn is_dns_answer(id: u16, reply: &[u8]) -> bool {
    let [high, low, flags, code, ..] = reply else {
        return false;
    };
    u16::from_be_bytes([*high, *low]) == id && flags & 0x80 != 0 && code & 0x0F == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarises_loss_latency_and_jitter() {
        let stats = Stats::from_samples(&[Some(10.0), None, Some(30.0), Some(20.0)]);
        assert_eq!(stats.loss_percent(), 25.0);
        assert_eq!(stats.average_ms, 20.0);
        assert_eq!(stats.jitter_ms, 15.0);
    }

    #[test]
    fn accepts_only_a_successful_matching_reply() {
        assert!(is_dns_answer(7, &[0, 7, 0x81, 0x80]));
        assert!(!is_dns_answer(8, &[0, 7, 0x81, 0x80]));
        assert!(!is_dns_answer(7, &[0, 7, 0x81, 0x85]));
        assert!(!is_dns_answer(7, &dns_query(7, 0)));
        assert!(!is_dns_answer(7, &[0]));
    }
}
