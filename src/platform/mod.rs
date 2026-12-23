use crate::domain::{DnsConfig, DnsStatus};
use crate::error::Result;
use std::sync::Arc;

mod instance;
pub use instance::{claim_instance, show_already_running};

#[cfg(not(windows))]
mod unsupported;
#[cfg(windows)]
mod windows;

pub trait DnsBackend: Send + Sync {
    fn adapters(&self) -> Result<Vec<String>>;
    /// The adapter that carries internet traffic right now.
    fn current_adapter(&self) -> Option<String> {
        None
    }
    fn status(&self, adapter: &str) -> Result<DnsStatus>;
    fn apply(&self, adapter: &str, config: &DnsConfig) -> Result<()>;
    fn clear(&self, adapter: &str) -> Result<()>;
}

pub fn backend() -> Arc<dyn DnsBackend> {
    #[cfg(windows)]
    return Arc::new(windows::WindowsDns);
    #[cfg(not(windows))]
    return Arc::new(unsupported::Unsupported);
}

/// Returns true when an elevated copy was started and this process should exit.
pub fn relaunch_elevated() -> bool {
    #[cfg(windows)]
    return windows::relaunch_elevated();
    #[cfg(not(windows))]
    return false;
}
