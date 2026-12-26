use super::DnsBackend;
use crate::domain::{DnsConfig, DnsStatus, IpFamily};
use crate::error::{Error, Result};

pub struct Unsupported;

fn unsupported() -> Error {
    Error::Command("This operating system is not supported yet.".into())
}

impl DnsBackend for Unsupported {
    fn adapters(&self) -> Result<Vec<String>> {
        Err(unsupported())
    }
    fn status(&self, _: &str) -> Result<DnsStatus> {
        Err(unsupported())
    }
    fn apply(&self, _: &str, _: &DnsConfig) -> Result<()> {
        Err(unsupported())
    }
    fn clear(&self, _: &str, _: &[IpFamily]) -> Result<()> {
        Err(unsupported())
    }
}
