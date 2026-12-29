//! Reads what League of Legends writes about its own connection.

/// Data rows of the network log have this many columns.
const COLUMNS: usize = 24;
const PING_COLUMN: usize = 8;
const MAX_PING_MS: u32 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchPing {
    pub latest_ms: u32,
    pub average_ms: u32,
}

/// The ping column of a `_netlog.txt`. Header and malformed lines are skipped.
pub fn parse_netlog(text: &str) -> Option<MatchPing> {
    let pings: Vec<u32> = text
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.trim().split(',').collect();
            if fields.len() != COLUMNS || fields[0].parse::<u64>().is_err() {
                return None;
            }
            let ping: u32 = fields[PING_COLUMN].parse().ok()?;
            (1..=MAX_PING_MS).contains(&ping).then_some(ping)
        })
        .collect();
    let latest_ms = *pings.last()?;
    let sum: u64 = pings.iter().map(|p| u64::from(*p)).sum();
    let average_ms = (sum / pings.len() as u64) as u32;
    Some(MatchPing {
        latest_ms,
        average_ms,
    })
}

/// The install folder named in Riot's product settings.
pub fn install_path(yaml: &str) -> Option<&str> {
    yaml.lines()
        .find_map(|line| line.trim().strip_prefix("product_install_full_path:"))
        .map(|value| value.trim().trim_matches('"'))
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pings_and_skips_other_lines() {
        let text = "2026-11-21T13-47-11: ping = how long, it takes\n\
            12046,X.X.X.X,58788,9144,9144,58788,0,41,100,0,0,0,0,0,51,0.0,1,51,51,51,51,38,38,1\n\
            bad,row\n\
            22047,X.X.X.X,62012,11297,2153,3224,0,59,120,0,0,0,0,0,59,1.5,2,59,59,59,59,56,56,0\n";
        let ping = parse_netlog(text).unwrap();
        assert_eq!((ping.latest_ms, ping.average_ms), (120, 110));
        assert_eq!(parse_netlog("header only"), None);
    }

    #[test]
    fn finds_the_install_folder() {
        let yaml = "a: 1\nproduct_install_full_path: \"D:/Games/League of Legends\"\n";
        assert_eq!(install_path(yaml), Some("D:/Games/League of Legends"));
        assert_eq!(install_path("a: 1"), None);
    }
}
