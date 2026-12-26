//! Finds, downloads, verifies and launches newer releases from GitHub.
//! Nothing is downloaded or installed unless the user asks for it.
use crate::domain::Progress;
use eframe::egui;
use sha2::{Digest, Sha256};
use std::error::Error;
use std::fmt::Write;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// "owner/name", filled in by GitHub Actions. Local builds have no updater.
pub const REPOSITORY: Option<&str> = option_env!("GITHUB_REPOSITORY");

const MAX_INSTALLER: u64 = 100 << 20;
const CHUNK: usize = 64 * 1024;

type Outcome<T> = Result<T, Box<dyn Error + Send + Sync>>;

/// A newer release that can be downloaded.
#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    url: String,
    digest: String,
    size: u64,
}

/// A downloaded and verified installer.
pub struct Installer {
    pub version: String,
    path: PathBuf,
}

impl Installer {
    /// Starts the installer, which replaces this version and reopens the app.
    pub fn run(&self) -> std::io::Result<()> {
        Command::new(&self.path)
            .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1"])
            .spawn()
            .map(drop)
    }
}

pub enum DownloadEvent {
    Progress(Progress),
    Done(Result<Installer, String>),
}

/// A running download. Dropping it cancels it.
pub struct Download {
    pub events: mpsc::Receiver<DownloadEvent>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Download {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Stored beside the app (Program Files): only administrators can tamper with it.
fn folder() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe.parent().unwrap_or(Path::new(".")).join("updates"))
}

/// Removes installers left over from earlier runs.
pub fn cleanup() {
    if let Ok(folder) = folder() {
        // Usually there is nothing to remove.
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// Looks for a newer release; `Ok(None)` means this one is the latest.
pub fn check(
    ctx: egui::Context,
    repo: &'static str,
) -> mpsc::Receiver<Result<Option<Release>, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        // A send error only means nobody is waiting any more.
        let _ = tx.send(latest(repo).map_err(|e| e.to_string()));
        ctx.request_repaint();
    });
    rx
}

pub fn download(ctx: egui::Context, release: Release) -> Download {
    let (tx, events) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let shared = cancel.clone();
    std::thread::spawn(move || {
        let report = |progress| {
            let _ = tx.send(DownloadEvent::Progress(progress));
            ctx.request_repaint();
        };
        let result = fetch(&release, &shared, report).map_err(|e| e.to_string());
        let _ = tx.send(DownloadEvent::Done(result));
        ctx.request_repaint();
    });
    Download { events, cancel }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        // Covers the whole body, so it has to allow for slow connections.
        .timeout_recv_body(Some(Duration::from_secs(600)))
        .user_agent("dns-pilot")
        .build()
        .into()
}

/// The checksum in the form GitHub reports it.
fn checksum(bytes: &[u8]) -> String {
    let mut text = String::from("sha256:");
    for byte in Sha256::digest(bytes) {
        // Writing into a String cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn parse(version: &str) -> Option<[u32; 3]> {
    let mut parts = version
        .trim_start_matches('v')
        .split('.')
        .map(|p| p.parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

fn latest(repo: &str) -> Outcome<Option<Release>> {
    let release: serde_json::Value = agent()
        .get(&format!(
            "https://api.github.com/repos/{repo}/releases/latest"
        ))
        .call()?
        .body_mut()
        .read_json()?;

    let tag = release["tag_name"].as_str().ok_or("release has no tag")?;
    let latest = parse(tag).ok_or("unreadable release version")?;
    if Some(latest) <= parse(env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let version = latest.map(|n| n.to_string()).join(".");
    let name = file_name(&version);
    let asset = release["assets"]
        .as_array()
        .and_then(|list| list.iter().find(|a| a["name"] == name.as_str()))
        .ok_or("release has no installer")?;
    let url = asset["browser_download_url"]
        .as_str()
        .ok_or("installer has no link")?;
    let digest = asset["digest"]
        .as_str()
        .ok_or("installer has no checksum")?;
    let size = asset["size"]
        .as_u64()
        .filter(|size| (1..=MAX_INSTALLER).contains(size))
        .ok_or("installer has an unexpected size")?;
    Ok(Some(Release {
        url: url.to_owned(),
        digest: digest.to_owned(),
        size,
        version,
    }))
}

fn file_name(version: &str) -> String {
    format!("DNSPilot-Setup-{version}.exe")
}

/// Kept in memory until verified, so a cancelled or bad file never reaches disk.
fn fetch(release: &Release, cancel: &AtomicBool, report: impl Fn(Progress)) -> Outcome<Installer> {
    let mut reader = agent()
        .get(&release.url)
        .call()?
        .into_body()
        .into_reader()
        .take(release.size + 1);
    let mut bytes = Vec::new();
    let mut chunk = vec![0; CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let length = reader.read(&mut chunk)?;
        if length == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..length]);
        report(Progress {
            done: bytes.len() as u64,
            total: release.size,
        });
    }
    if bytes.len() as u64 != release.size || checksum(&bytes) != release.digest {
        return Err("downloaded file failed verification".into());
    }
    let folder = folder()?;
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(file_name(&release.version));
    std::fs::write(&path, bytes)?;
    Ok(Installer {
        version: release.version.clone(),
        path,
    })
}

#[cfg(test)]
mod tests {
    use super::{checksum, parse};

    #[test]
    fn compares_versions_numerically() {
        assert!(parse("v0.1.10") > parse("0.1.9"));
        assert_eq!(parse("latest"), None);
    }

    #[test]
    fn formats_checksums_like_github() {
        assert_eq!(
            checksum(b"abc"),
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
