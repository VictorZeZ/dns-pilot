use super::DnsBackend;
use crate::domain::{DnsConfig, DnsStatus, IpFamily, Link};
use crate::error::{Error, Result};
use ipconfig::{Adapter, IfType, OperStatus};
use socket2::Socket;
use std::ffi::OsString;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::AsRawSocket;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Globalization::{CP_OEMCP, MultiByteToWideChar};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    ConvertInterfaceAliasToLuid, GetIfEntry2, ICMP_ECHO_REPLY, IcmpCloseHandle, IcmpCreateFile,
    IcmpSendEcho, MIB_IF_ROW2,
};
use windows_sys::Win32::Networking::WinSock::{
    IP_UNICAST_IF, IPPROTO_IP, IPPROTO_IPV6, IPV6_UNICAST_IF, SOCKET, setsockopt,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use winit::platform::windows::WindowExtWindows;
use winit::window::Window;
use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct WindowsDns;

/// The system shadow would outline the transparent margin around the window,
/// where the app draws its own softer one.
pub fn remove_native_shadow(window: &Window) {
    window.set_undecorated_shadow(false);
}

fn is_admin() -> bool {
    // SAFETY: takes no arguments and only reads the process token.
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn relaunch_elevated() -> bool {
    if is_admin() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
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

/// The full path, so a file planted beside the app is never run elevated.
fn system_tool(name: &str) -> Result<PathBuf> {
    let mut buffer = [0_u16; 260];
    // SAFETY: the buffer is valid for the length passed.
    let length = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
    match buffer.get(..length as usize) {
        Some(path) if !path.is_empty() => {
            Ok(PathBuf::from(OsString::from_wide(path)).join(format!("{name}.exe")))
        }
        _ => Err(Error::Command("Could not find the Windows folder.".into())),
    }
}

/// Console tools write in the OEM code page, not UTF-8.
fn oem_text(bytes: &[u8]) -> String {
    let mut wide = vec![0_u16; bytes.len()];
    // SAFETY: both buffers are valid for the lengths passed.
    let length = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            wide.as_mut_ptr(),
            wide.len() as i32,
        )
    };
    wide.truncate(length.max(0) as usize);
    String::from_utf16_lossy(&wide)
}

fn run(program: &str, args: &[&str]) -> Result<()> {
    crate::journal::add(format!("> {program} {}", args.join(" ")));
    let out = Command::new(system_tool(program)?)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if out.status.success() {
        return Ok(());
    }
    let text = oem_text(&out.stdout);
    let line = text.lines().find(|l| !l.trim().is_empty());
    Err(Error::Command(
        line.unwrap_or("The command failed.").trim().to_owned(),
    ))
}

fn require_admin() -> Result<()> {
    if is_admin() {
        Ok(())
    } else {
        Err(Error::Command(
            "Restart DNS Pilot and allow the Windows permission prompt.".into(),
        ))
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

/// The interface index, if Windows says the adapter is real hardware. TAP and
/// TUN adapters used by VPNs are not.
fn hardware_index(alias: &str) -> Option<u32> {
    let alias: Vec<u16> = alias.encode_utf16().chain(Some(0)).collect();
    // SAFETY: MIB_IF_ROW2 is plain data for which all zeroes is valid.
    let mut row: MIB_IF_ROW2 = unsafe { std::mem::zeroed() };
    // SAFETY: the alias is NUL-terminated and both outputs are valid for writes.
    let found = unsafe {
        ConvertInterfaceAliasToLuid(alias.as_ptr(), &mut row.InterfaceLuid) == 0
            && GetIfEntry2(&mut row) == 0
    };
    // The lowest flag bit is HardwareInterface.
    let hardware = row.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
    (found && hardware).then_some(row.InterfaceIndex)
}

pub fn use_interface(socket: &Socket, index: u32, ipv6: bool) -> std::io::Result<()> {
    // Windows expects network byte order for IPv4 only.
    let (level, option, value) = if ipv6 {
        (IPPROTO_IPV6, IPV6_UNICAST_IF, index)
    } else {
        (IPPROTO_IP, IP_UNICAST_IF, index.to_be())
    };
    // SAFETY: the socket is open and `value` is valid for the length passed.
    let code = unsafe {
        setsockopt(
            socket.as_raw_socket() as SOCKET,
            level,
            option,
            (&raw const value).cast(),
            size_of::<u32>() as i32,
        )
    };
    if code == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

pub fn ping(target: Ipv4Addr, timeout: Duration) -> Option<u32> {
    const DATA: [u8; 32] = [0; 32];
    /// Room for one reply, the echoed data and an ICMP error.
    #[repr(C)]
    struct Reply {
        echo: ICMP_ECHO_REPLY,
        extra: [u8; DATA.len() + 8],
    }
    // SAFETY: takes no arguments.
    let handle = unsafe { IcmpCreateFile() };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: Reply is plain data for which all zeroes is valid.
    let mut reply: Reply = unsafe { std::mem::zeroed() };
    // SAFETY: the handle is open, and both buffers are valid for the sizes
    // passed. The address is already in network byte order in memory.
    let count = unsafe {
        IcmpSendEcho(
            handle,
            u32::from_ne_bytes(target.octets()),
            DATA.as_ptr().cast(),
            DATA.len() as u16,
            std::ptr::null(),
            (&raw mut reply).cast(),
            size_of::<Reply>() as u32,
            timeout.as_millis() as u32,
        )
    };
    // SAFETY: the handle was opened above and is closed once.
    unsafe { IcmpCloseHandle(handle) };
    (count > 0 && reply.echo.Status == 0).then_some(reply.echo.RoundTripTime)
}

/// One string value of an adapter's TCP/IP settings, split into addresses.
fn registry_list(service: &str, adapter_id: &str, value: &str) -> Vec<String> {
    let path =
        format!(r"SYSTEM\CurrentControlSet\Services\{service}\Parameters\Interfaces\{adapter_id}");
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(path)
        .and_then(|key| key.get_value::<String, _>(value))
        .unwrap_or_default()
        .split([',', ' '])
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The registry NameServer value holds only manual entries, never DHCP ones.
fn manual_dns(adapter: &Adapter) -> DnsStatus {
    let read = |service| registry_list(service, adapter.adapter_name(), "NameServer");
    DnsStatus {
        v4: read("Tcpip"),
        v6: read("Tcpip6"),
    }
}

/// What the adapter would use with nothing set by hand.
fn automatic_dns(adapter: &Adapter, manual: &DnsStatus) -> Vec<IpAddr> {
    let mut servers: Vec<IpAddr> = registry_list("Tcpip", adapter.adapter_name(), "DhcpNameServer")
        .iter()
        .filter_map(|s| s.parse().ok())
        .collect();
    let need_v4 = servers.is_empty() && manual.v4.is_empty();
    servers.extend(adapter.dns_servers().iter().filter(|ip| match ip {
        IpAddr::V4(_) => need_v4,
        // fec0::/10 are placeholders Windows lists when it has no IPv6 server.
        IpAddr::V6(v6) => manual.v6.is_empty() && v6.segments()[0] & 0xffc0 != 0xfec0,
    }));
    servers
}

impl DnsBackend for WindowsDns {
    fn adapters(&self) -> Result<Vec<String>> {
        Ok(active_adapters()?
            .iter()
            .map(|a| a.friendly_name().to_owned())
            .collect())
    }

    fn current_adapter(&self) -> Option<String> {
        // Connecting a UDP socket sends nothing; it only asks Windows for the route.
        let route = |bind: &str, target: &str| -> Option<IpAddr> {
            let socket = UdpSocket::bind(bind).ok()?;
            socket.connect(target).ok()?;
            Some(socket.local_addr().ok()?.ip())
        };
        let ip = route("0.0.0.0:0", "1.1.1.1:53")
            .or_else(|| route("[::]:0", "[2606:4700:4700::1111]:53"))?;
        let list = active_adapters().ok()?;
        let found = list.iter().find(|a| a.ip_addresses().contains(&ip))?;
        Some(found.friendly_name().to_owned())
    }

    fn status(&self, adapter: &str) -> Result<DnsStatus> {
        let list = active_adapters()?;
        let found = list.iter().find(|a| a.friendly_name() == adapter);
        Ok(found.map(manual_dns).unwrap_or_default())
    }

    fn direct_link(&self) -> Option<Link> {
        let list = active_adapters().ok()?;
        let routed = self.current_adapter();
        let is_routed = |a: &Adapter| routed.as_deref() == Some(a.friendly_name());
        let physical = list
            .iter()
            .filter(|a| !a.gateways().is_empty())
            .filter_map(|a| Some((a, hardware_index(a.friendly_name())?)))
            // The routed adapter if it is physical, else the preferred one.
            .min_by_key(|(a, _)| (!is_routed(a), a.ipv4_metric()));
        // Virtual machines and PPPoE have no physical adapter with a gateway.
        let (adapter, index) = physical.or_else(|| {
            let a = list.iter().find(|a| is_routed(a))?;
            Some((a, a.ipv6_if_index()))
        })?;
        let manual = manual_dns(adapter);
        Some(Link {
            name: adapter.friendly_name().to_owned(),
            index,
            automatic: automatic_dns(adapter, &manual),
            manual,
            behind_vpn: routed.is_some() && !is_routed(adapter),
        })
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

    fn clear(&self, adapter: &str, families: &[IpFamily]) -> Result<()> {
        require_admin()?;
        let name = format!("name={adapter}");
        let mut result = Ok(());
        // Every family is attempted even if an earlier one fails.
        for family in families {
            let family = match family {
                IpFamily::V4 => "ipv4",
                IpFamily::V6 => "ipv6",
            };
            let args = [
                "interface",
                family,
                "set",
                "dnsservers",
                &name,
                "source=dhcp",
            ];
            result = result.and(run("netsh", &args));
        }
        result?;
        run("ipconfig", &["/flushdns"])
    }
}
