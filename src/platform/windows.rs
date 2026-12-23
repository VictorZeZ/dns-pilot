use super::DnsBackend;
use crate::domain::{DnsConfig, DnsStatus};
use crate::error::{Error, Result};
use ipconfig::{Adapter, IfType, OperStatus};
use std::os::windows::{ffi::OsStrExt, process::CommandExt};
use std::process::Command;
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct WindowsDns;

fn is_admin() -> bool {
    // SAFETY: takes no arguments and only reads the process token.
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn relaunch_elevated() -> bool {
    if is_admin() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let verb: Vec<u16> = "runas".encode_utf16().chain(Some(0)).collect();
    // SAFETY: both strings are NUL-terminated and outlive the call.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    result as usize > 32
}

fn run(program: &str, args: &[&str]) -> Result<()> {
    if cfg!(debug_assertions) {
        eprintln!("[run] {program} {args:?}");
    }
    let out = Command::new(program).args(args).creation_flags(CREATE_NO_WINDOW).output()?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| !l.trim().is_empty());
    Err(Error::Command(line.unwrap_or("The command failed.").trim().to_owned()))
}

fn require_admin() -> Result<()> {
    if is_admin() {
        Ok(())
    } else {
        Err(Error::Command("Restart DNS Pilot and allow the Windows permission prompt.".into()))
    }
}

/// Native IP Helper call: takes milliseconds, unlike starting PowerShell.
fn active_adapters() -> Result<Vec<Adapter>> {
    let mut list = ipconfig::get_adapters().map_err(|e| Error::Command(e.to_string()))?;
    list.retain(|a| {
        a.oper_status() == OperStatus::IfOperStatusUp && a.if_type() != IfType::SoftwareLoopback
    });
    // Adapters with a gateway are the ones actually reaching the network.
    list.sort_by_key(|a| a.gateways().is_empty());
    Ok(list)
}

impl DnsBackend for WindowsDns {
    fn adapters(&self) -> Result<Vec<String>> {
        Ok(active_adapters()?.iter().map(|a| a.friendly_name().to_owned()).collect())
    }

    fn status(&self, adapter: &str) -> Result<DnsStatus> {
        let list = active_adapters()?;
        let Some(found) = list.iter().find(|a| a.friendly_name() == adapter) else {
            return Ok(DnsStatus::default());
        };
        // The registry NameServer value holds only manual entries, never DHCP ones.
        let read = |service: &str| -> Vec<String> {
            let path = format!(
                r"SYSTEM\CurrentControlSet\Services\{service}\Parameters\Interfaces\{}",
                found.adapter_name()
            );
            RegKey::predef(HKEY_LOCAL_MACHINE)
                .open_subkey(path)
                .and_then(|key| key.get_value::<String, _>("NameServer"))
                .unwrap_or_default()
                .split([',', ' '])
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        };
        Ok(DnsStatus { v4: read("Tcpip"), v6: read("Tcpip6") })
    }

    fn apply(&self, adapter: &str, config: &DnsConfig) -> Result<()> {
        require_admin()?;
        let name = format!("name={adapter}");
        for (i, ip) in config.servers.iter().enumerate() {
            let family = if ip.is_ipv4() { "ipv4" } else { "ipv6" };
            let address = format!("address={ip}");
            let mut args = vec!["interface", family];
            if i == 0 {
                args.extend(["set", "dnsservers", &name, "source=static", &address]);
            } else {
                args.extend(["add", "dnsservers", &name, &address, "index=2"]);
            }
            // Skipping validation avoids a multi-second probe of the server.
            args.push("validate=no");
            run("netsh", &args)?;
        }
        run("ipconfig", &["/flushdns"])
    }

    fn clear(&self, adapter: &str) -> Result<()> {
        require_admin()?;
        let name = format!("name={adapter}");
        let reset = |family| {
            run("netsh", &["interface", family, "set", "dnsservers", &name, "source=dhcp"])
        };
        let (v4, v6) = (reset("ipv4"), reset("ipv6"));
        v4.and(v6)?;
        run("ipconfig", &["/flushdns"])
    }
}
