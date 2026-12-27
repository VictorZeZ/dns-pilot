use crate::domain::{DnsConfig, DnsStatus, IpFamily, Link};
use crate::error::Result;
use std::net::UdpSocket;
use std::sync::Arc;

mod instance;
pub use instance::{claim_instance, listen_for_restore, show_already_running, signal_restore};
mod tray;
pub use tray::{MainWindow, Tray, TrayEvent, WorkArea, make_bare_popup, work_area};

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
    fn clear(&self, adapter: &str, families: &[IpFamily]) -> Result<()>;
    /// The physical adapter that reaches the internet, even while a VPN is on.
    fn direct_link(&self) -> Option<Link> {
        None
    }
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

/// Turns off the system's own shadow around the borderless window.
pub fn remove_native_shadow(cc: &eframe::CreationContext<'_>) {
    #[cfg(windows)]
    if let Some(window) = cc.winit_window() {
        windows::remove_native_shadow(window);
    }
    #[cfg(not(windows))]
    let _ = cc;
}

/// Keeps a socket's traffic on one adapter, so a VPN cannot capture the test.
pub fn use_interface(socket: &UdpSocket, index: u32, ipv6: bool) -> std::io::Result<()> {
    #[cfg(windows)]
    return windows::use_interface(socket, index, ipv6);
    #[cfg(not(windows))]
    {
        let _ = (socket, index, ipv6);
        Ok(())
    }
}
