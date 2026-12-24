use super::DnsStatus;
use std::net::IpAddr;

/// The physical connection to the internet, underneath any VPN.
#[derive(Debug, Clone, Default)]
pub struct Link {
    pub name: String,
    /// Windows interface index, used to keep test traffic on this adapter.
    pub index: u32,
    /// DNS servers set by hand on this adapter.
    pub manual: DnsStatus,
    /// Servers the router or provider hands out when nothing is set by hand.
    pub automatic: Vec<IpAddr>,
    /// True when other traffic currently goes elsewhere, such as into a VPN.
    pub behind_vpn: bool,
}
