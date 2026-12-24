use super::DnsBackend;
use crate::domain::{DnsConfig, DnsStatus, IpFamily};
use crate::error::{Error, Result};

pub struct Unsupported;

impl DnsBackend for Unsupported {
    fn adapters(&self) -> Result<Vec<String>> {
        Err(Error::Unsupported)
    }
    fn status(&self, _: &str) -> Result<DnsStatus> {
        Err(Error::Unsupported)
    }
    fn apply(&self, _: &str, _: &DnsConfig) -> Result<()> {
        Err(Error::Unsupported)
    }
    fn clear(&self, _: &str, _: &[IpFamily]) -> Result<()> {
        Err(Error::Unsupported)
    }
}
