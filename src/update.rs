//! Finds, downloads, verifies and launches newer releases from GitHub.
use crate::journal;
use eframe::egui;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

/// "owner/name", filled in by GitHub Actions. Local builds have no updater.
pub const REPOSITORY: Option<&str> = option_env!("GITHUB_REPOSITORY");

pub struct Ready {
    pub version: String,
    installer: PathBuf,
}

impl Ready {
    /// Starts the installer, which replaces this version and reopens the app.
    pub fn install(&self) -> std::io::Result<()> {
        Command::new(&self.installer)
            .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1"])
            .spawn()
            .map(drop)
    }
}

pub fn start(ctx: egui::Context) -> mpsc::Receiver<Option<Ready>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let ready = REPOSITORY.and_then(|repo| {
            fetch(repo).unwrap_or_else(|e| {
                journal::add(format!("Update check failed: Error: {e}"));
                None
            })
        });
        let _ = tx.send(ready);
        ctx.request_repaint();
    });
    rx
}

fn parse(version: &str) -> Option<[u32; 3]> {
    let mut parts = version
        .trim_start_matches('v')
        .split('.')
        .map(|p| p.parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

fn fetch(repo: &str) -> Result<Option<Ready>, Box<dyn std::error::Error>> {
    // Stored beside the app (Program Files): only administrators can tamper with it.
    let exe = std::env::current_exe()?;
    let folder = exe.parent().unwrap_or(Path::new(".")).join("updates");
    // Removes installers left over from earlier updates.
    let _ = std::fs::remove_dir_all(&folder);

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .user_agent("dns-pilot")
        .build();
    let release: serde_json::Value = agent
        .get(&format!(
            "https://api.github.com/repos/{repo}/releases/latest"
        ))
        .call()?
        .into_json()?;

    let tag = release["tag_name"].as_str().ok_or("release has no tag")?;
    let latest = parse(tag).ok_or("unreadable release version")?;
    if Some(latest) <= parse(env!("CARGO_PKG_VERSION")) {
        journal::add("DNS Pilot is up to date");
        return Ok(None);
    }
    let version = latest.map(|n| n.to_string()).join(".");
    let name = format!("DNSPilot-Setup-{version}.exe");
    let asset = release["assets"]
        .as_array()
        .and_then(|list| list.iter().find(|a| a["name"] == name.as_str()))
        .ok_or("release has no installer")?;
    let url = asset["browser_download_url"]
        .as_str()
        .ok_or("installer has no link")?;
    let expected = asset["digest"]
        .as_str()
        .ok_or("installer has no checksum")?;

    journal::add(format!("Downloading version {version}"));
    let mut bytes = Vec::new();
    agent
        .get(url)
        .call()?
        .into_reader()
        .take(100 << 20)
        .read_to_end(&mut bytes)?;
    if format!("sha256:{:x}", Sha256::digest(&bytes)) != expected {
        return Err("downloaded file failed verification".into());
    }
    std::fs::create_dir_all(&folder)?;
    let installer = folder.join(name);
    std::fs::write(&installer, bytes)?;
    journal::add(format!("Version {version} is ready to install"));
    Ok(Some(Ready { version, installer }))
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn compares_versions_numerically() {
        assert!(parse("v0.1.10") > parse("0.1.9"));
        assert_eq!(parse("latest"), None);
    }
}
