mod dns;
// The finder's tab arrives in the next stage.
#[allow(dead_code, reason = "used by the engine, which has no UI yet")]
mod finder;
mod link;
mod probe;
mod progress;
mod provider;
mod quality;
mod settings;

pub use dns::{DnsConfig, DnsStatus, IpFamily};
#[allow(unused_imports, reason = "the Finder tab will use the rest")]
pub use finder::{
    CheckType, Failure, HostCheck, HostResult, Problem, Profile, Report, Verdict, http_status,
    judge, parse_profiles, unfixable,
};
pub use link::Link;
pub use probe::{Depth, PARALLEL, Stats, a_query, dns_query, is_dns_answer, public_addresses};
pub use progress::Progress;
pub use provider::{FamilyChoice, InvalidProvider, Kind, Provider, same_name};
pub use quality::{Grade, Quality};
pub use settings::{CloseAction, CloseStep, Settings, ThemeChoice};
