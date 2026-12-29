//! Live readings, taken off the UI thread: DNS ping and the match log.
use super::scan;
use crate::domain::{MatchPing, install_path, parse_netlog};
use crate::platform::{self, DnsBackend};
use eframe::egui;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant, SystemTime};

const INTERVAL: Duration = Duration::from_secs(1);
const TIMEOUT: Duration = Duration::from_millis(900);
/// Adapters and the log change slowly, so they are read less often.
const REFRESH_EVERY: u32 = 5;
/// The game adds a row about every 10 seconds during a match.
const LIVE_AGE: Duration = Duration::from_secs(60);
const TAIL: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatchStatus {
    pub ping: MatchPing,
    /// The log is still being written.
    pub live: bool,
}

pub struct Sample {
    pub ping_ms: Option<u32>,
    pub match_status: Option<MatchStatus>,
}

/// Dropping the receiver ends the thread.
pub struct Monitor {
    pub samples: mpsc::Receiver<Sample>,
}

pub fn start(ctx: egui::Context, backend: Arc<dyn DnsBackend>) -> Monitor {
    let (tx, samples) = mpsc::channel();
    std::thread::spawn(move || {
        let mut match_status = None;
        let mut servers = Vec::new();
        for round in 0_u32.. {
            let started = Instant::now();
            if round % REFRESH_EVERY == 0 {
                servers = backend.active_dns();
                match_status = read_match();
            }
            let ping_ms = dns_ping(&servers, round);
            let sample = Sample {
                ping_ms,
                match_status,
            };
            if tx.send(sample).is_err() {
                break;
            }
            ctx.request_repaint();
            std::thread::sleep(INTERVAL.saturating_sub(started.elapsed()));
        }
    });
    Monitor { samples }
}

/// Round trip to the preferred server, or the alternate if that one is silent,
/// along the normal route.
fn dns_ping(servers: &[IpAddr], round: u32) -> Option<u32> {
    servers.iter().take(2).find_map(|ip| {
        let socket = scan::connect(*ip, None).ok()?;
        let id = socket.local_addr().ok()?.port();
        scan::ask(&socket, id, round, TIMEOUT).map(|ms| ms.round() as u32)
    })
}

fn game_logs() -> PathBuf {
    let (metadata, default) = platform::league_locations();
    let install = std::fs::read_to_string(metadata)
        .ok()
        .and_then(|yaml| install_path(&yaml).map(PathBuf::from))
        .unwrap_or(default);
    install.join("Logs").join("GameLogs")
}

/// The most recently written network log, one folder per match.
fn newest_log(folder: &Path) -> Option<(SystemTime, PathBuf)> {
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|game| std::fs::read_dir(game.path()).ok())
        .flat_map(|files| files.flatten())
        .filter(|f| f.file_name().to_string_lossy().ends_with("_netlog.txt"))
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
        .max()
}

/// Only the end is read, so a huge or odd file costs little.
fn tail(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(TAIL).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// None before the first match, or without League installed.
fn read_match() -> Option<MatchStatus> {
    let (written, path) = newest_log(&game_logs())?;
    let ping = parse_netlog(&tail(&path).ok()?)?;
    let live = written.elapsed().is_ok_and(|age| age < LIVE_AGE);
    Some(MatchStatus { ping, live })
}
