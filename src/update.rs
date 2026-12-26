//! Finds, downloads, verifies and launches newer releases from GitHub.
//! Nothing is downloaded or installed unless the user asks for it.
use crate::domain::Progress;
use eframe::egui;
use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};
use std::error::Error;
use std::fmt::Write;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// The minisign key releases are signed with, filled in by GitHub Actions.
const PUBLIC_KEY: Option<&str> = option_env!("UPDATE_PUBLIC_KEY");
/// "owner/name", filled in by GitHub Actions. Without it, or without a key to
/// verify releases with, there is no updater.
pub const REPOSITORY: Option<&str> = match PUBLIC_KEY {
    Some(key) if !key.is_empty() => option_env!("GITHUB_REPOSITORY"),
    _ => None,
};

const MAX_INSTALLER: u64 = 100 << 20;
const MAX_SIGNATURE: u64 = 4096;
const CHUNK: usize = 64 * 1024;

type Outcome<T> = Result<T, Box<dyn Error + Send + Sync>>;

/// A newer release that can be downloaded.
#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    url: String,
    digest: String,
    size: u64,
    signature_url: String,
}

/// A downloaded and verified installer.
pub struct Installer {
    pub version: String,
    path: PathBuf,
    signature: String,
}

impl Installer {
    /// Starts the installer, which replaces this version and reopens the app.
    pub fn run(&self) -> Outcome<()> {
        // The file may have changed since it was downloaded.
        let bytes = std::fs::read(&self.path)?;
        verify(&bytes, &self.signature, &file_name(&self.version))?;
        Command::new(&self.path)
            .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1"])
            .spawn()?;
        Ok(())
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
    parse_release(&release, env!("CARGO_PKG_VERSION"))
}

fn asset<'a>(release: &'a serde_json::Value, name: &str) -> Option<&'a serde_json::Value> {
    release["assets"]
        .as_array()?
        .iter()
        .find(|a| a["name"] == name)
}

fn parse_release(release: &serde_json::Value, current: &str) -> Outcome<Option<Release>> {
    let tag = release["tag_name"].as_str().ok_or("release has no tag")?;
    let latest = parse(tag).ok_or("unreadable release version")?;
    if Some(latest) <= parse(current) {
        return Ok(None);
    }
    let version = latest.map(|n| n.to_string()).join(".");
    let name = file_name(&version);
    let installer = asset(release, &name).ok_or("release has no installer")?;
    let url = installer["browser_download_url"]
        .as_str()
        .ok_or("installer has no link")?;
    let digest = installer["digest"]
        .as_str()
        .ok_or("installer has no checksum")?;
    let size = installer["size"]
        .as_u64()
        .filter(|size| (1..=MAX_INSTALLER).contains(size))
        .ok_or("installer has an unexpected size")?;
    let signature_url = asset(release, &format!("{name}.minisig"))
        .and_then(|a| a["browser_download_url"].as_str())
        .ok_or("release has no signature")?;
    Ok(Some(Release {
        url: url.to_owned(),
        digest: digest.to_owned(),
        size,
        signature_url: signature_url.to_owned(),
        version,
    }))
}

/// Checks who signed the file, and that the signature was made for this name,
/// so an old installer cannot be passed off as a newer one.
fn verify_with(key: &str, bytes: &[u8], signature: &str, name: &str) -> Outcome<()> {
    let signature = Signature::decode(signature)?;
    PublicKey::from_base64(key)?.verify(bytes, &signature, false)?;
    if signature.trusted_comment() != name {
        return Err("signature belongs to another file".into());
    }
    Ok(())
}

fn verify(bytes: &[u8], signature: &str, name: &str) -> Outcome<()> {
    let key = PUBLIC_KEY.ok_or("this build cannot verify updates")?;
    verify_with(key, bytes, signature, name)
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
    let signature = agent()
        .get(&release.signature_url)
        .call()?
        .body_mut()
        .with_config()
        .limit(MAX_SIGNATURE)
        .read_to_string()?;
    verify(&bytes, &signature, &file_name(&release.version))?;
    let folder = folder()?;
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(file_name(&release.version));
    std::fs::write(&path, bytes)?;
    Ok(Installer {
        version: release.version.clone(),
        path,
        signature,
    })
}

#[cfg(test)]
mod tests {
    use super::{checksum, parse, parse_release, verify_with};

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

    #[test]
    fn requires_a_newer_signed_release() {
        let name = "DNSPilot-Setup-0.1.9.exe";
        let mut release = serde_json::json!({
            "tag_name": "v0.1.9",
            "assets": [{"name": name, "browser_download_url": "u", "digest": "d", "size": 3}],
        });
        assert!(parse_release(&release, "0.1.9").unwrap().is_none());
        assert!(parse_release(&release, "0.1.8").is_err());
        let signature = serde_json::json!(
            {"name": format!("{name}.minisig"), "browser_download_url": "s"}
        );
        release["assets"].as_array_mut().unwrap().push(signature);
        assert!(parse_release(&release, "0.1.8").unwrap().is_some());
    }

    #[test]
    fn verifies_content_and_file_name() {
        // Signs the bytes "abc"; the matching secret key was thrown away.
        let key = "RWRJJvtXju8PhcJxvvfVvhYwPIUH3C7s8LCnxLn85qFWY9bJfmmwq5nu";
        let signature = "untrusted comment: signature from rsign secret key\n\
         RURJJvtXju8Phfe/MikEAlricybqgcfx/QlbXYhqePxZDXe6KgdgCHxuvPPXKCcxhJx/qL0WEDugsUDexL2zotJVg+DoHjGUnQ0=\n\
         trusted comment: DNSPilot-Setup-0.1.9.exe\n\
         p76Or4Qe7PSljZy9BdNwNqK9hd0uUo0nNCPYajwdjdJOAwROXyNbCZ+39+ahO7plc+S5q+1Z3Vy/CiexGjH+Bg==\n";
        let name = "DNSPilot-Setup-0.1.9.exe";
        assert!(verify_with(key, b"abc", signature, name).is_ok());
        assert!(verify_with(key, b"abd", signature, name).is_err());
        assert!(verify_with(key, b"abc", signature, "DNSPilot-Setup-0.2.0.exe").is_err());
    }
}
