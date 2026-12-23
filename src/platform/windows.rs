use super::DnsBackend;
use crate::domain::{DnsConfig, DnsStatus};
use crate::error::{Error, Result};
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct WindowsDns;

/// Runs a PowerShell script without flashing a console window.
fn powershell(script: &str) -> Result<String> {
    let script = format!(
        "$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}"
    );
    if cfg!(debug_assertions) {
        eprintln!("[powershell] {script}");
    }
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    if cfg!(debug_assertions) {
        eprintln!("[powershell error] {err}");
    }
    let lower = err.to_lowercase();
    Err(Error::Command(
        if lower.contains("access is denied") || lower.contains("permissiondenied") {
            "Access denied. Run DNS Pilot as administrator.".into()
        } else {
            err.lines().next().unwrap_or("The command failed.").to_owned()
        },
    ))
}

/// PowerShell single-quoted literal (it also treats curly quotes as quotes).
fn quote(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

impl DnsBackend for WindowsDns {
    fn adapters(&self) -> Result<Vec<String>> {
        // Physical adapters first, so the default selection is not a VPN or virtual one.
        let out = powershell(
            "Get-NetAdapter | Where-Object Status -eq 'Up' | \
             Sort-Object @{e={-not $_.HardwareInterface}}, Name | ForEach-Object Name",
        )?;
        Ok(out.lines().map(str::to_owned).collect())
    }

    fn status(&self, adapter: &str) -> Result<DnsStatus> {
        // The registry NameServer value holds only manual entries, never DHCP ones.
        let out = powershell(&format!(
            "$g=(Get-NetAdapter | Where-Object Name -eq {}).InterfaceGuid; \
             foreach($s in 'Tcpip','Tcpip6'){{ \
             $p=\"HKLM:\\SYSTEM\\CurrentControlSet\\Services\\$s\\Parameters\\Interfaces\\$g\"; \
             'row:' + (Get-ItemProperty -Path $p -ErrorAction SilentlyContinue).NameServer }}",
            quote(adapter)
        ))?;
        let mut rows = out.lines().filter_map(|l| l.strip_prefix("row:")).map(|row| {
            row.split([',', ' '])
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        });
        Ok(DnsStatus {
            v4: rows.next().unwrap_or_default(),
            v6: rows.next().unwrap_or_default(),
        })
    }

    fn apply(&self, adapter: &str, config: &DnsConfig) -> Result<()> {
        let servers: Vec<String> = config.servers.iter().map(|ip| format!("'{ip}'")).collect();
        powershell(&format!(
            "Set-DnsClientServerAddress -InterfaceAlias {} -ServerAddresses @({}); Clear-DnsClientCache",
            quote(adapter),
            servers.join(",")
        ))?;
        Ok(())
    }

    fn clear(&self, adapter: &str) -> Result<()> {
        powershell(&format!(
            "Set-DnsClientServerAddress -InterfaceAlias {} -ResetServerAddresses; Clear-DnsClientCache",
            quote(adapter)
        ))?;
        Ok(())
    }
}
