//! In-memory activity log shown inside the app.
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

static START: LazyLock<Instant> = LazyLock::new(Instant::now);
static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn add(message: impl AsRef<str>) {
    let line = format!(
        "{:>8.2}s  {}",
        START.elapsed().as_secs_f32(),
        message.as_ref()
    );
    if let Ok(mut lines) = LINES.lock() {
        lines.push(line);
        let extra = lines.len().saturating_sub(300);
        lines.drain(..extra);
    }
}

pub fn lines() -> Vec<String> {
    LINES.lock().map(|l| l.clone()).unwrap_or_default()
}

pub fn clear() {
    if let Ok(mut lines) = LINES.lock() {
        lines.clear();
    }
}
