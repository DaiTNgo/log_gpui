//! Breadcrumbs: a bounded in-memory ring of what the user did (opened a
//! file, switched a tab, ran a Search, connected a Device, changed a
//! setting), each with the time it happened. Save Diagnostics (`diagnostics`)
//! prints them, so a slow frame or an error can be tied to what came before.
//!
//! Names and counts only. A call site never passes a line of a log, the text
//! of a Search or a Highlight Rule, a password, a token or a Device's host:
//! a Search is its match count, a Device is "a device". The report also
//! scrubs every breadcrumb like any other free text. Nothing is written to
//! disk and nothing leaves the process.

use std::collections::VecDeque;
use std::sync::Mutex;

/// How many breadcrumbs the ring keeps (the oldest go first).
pub const CAPACITY: usize = 300;
/// The longest detail kept, in characters.
const DETAIL_MAX: usize = 160;

/// One thing that happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    /// Wall-clock time, in milliseconds since the Unix epoch (UTC).
    pub time_ms: u64,
    /// `open-file`, `close-tab`, `switch-tab`, `search-run`, ...
    pub kind: String,
    pub detail: String,
}

/// The ring, without the global, so tests have their own.
#[derive(Debug, Default)]
pub struct Ring {
    items: VecDeque<Crumb>,
}

impl Ring {
    pub fn push(&mut self, time_ms: u64, kind: &str, detail: String) {
        if self.items.len() >= CAPACITY {
            self.items.pop_front();
        }
        let detail: String = detail.chars().take(DETAIL_MAX).collect();
        self.items.push_back(Crumb { time_ms, kind: kind.to_string(), detail });
    }

    /// Oldest first.
    pub fn snapshot(&self) -> Vec<Crumb> {
        self.items.iter().cloned().collect()
    }
}

static RING: Mutex<Ring> = Mutex::new(Ring { items: VecDeque::new() });

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Notes that `kind` happened, with `detail` (names and counts only).
pub fn record(kind: &str, detail: String) {
    if let Ok(mut r) = RING.lock() {
        r.push(now_ms(), kind, detail);
    }
}

/// The breadcrumbs so far, oldest first.
pub fn snapshot() -> Vec<Crumb> {
    RING.lock().map(|r| r.snapshot()).unwrap_or_default()
}

/// A setting's key is one whose value must not be noted: anything that
/// could hold a secret or a host.
pub fn is_sensitive_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    ["token", "password", "secret", "host", "user", "key", "path", "dir", "url"].iter().any(|w| k.contains(w))
}

/// What a changed setting notes: the key, and its value unless the key is sensitive.
pub fn setting_detail(key: &str, value: &str) -> String {
    if is_sensitive_key(key) {
        format!("{key} (value left out)")
    } else {
        format!("{key} = {value}")
    }
}

/// Notes that the setting `key` changed.
pub fn record_setting(key: &str, value: &str) {
    record("setting-changed", setting_detail(key, value));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_keeps_the_newest_and_caps_the_detail() {
        let mut r = Ring::default();
        for i in 0..(CAPACITY as u64 + 20) {
            r.push(i, "k", format!("n{i}"));
        }
        let s = r.snapshot();
        assert_eq!(s.len(), CAPACITY);
        assert_eq!(s[0].detail, "n20");
        assert_eq!(s.last().unwrap().time_ms, CAPACITY as u64 + 19);
        r.push(0, "k", "x".repeat(1000));
        assert_eq!(r.snapshot().last().unwrap().detail.chars().count(), DETAIL_MAX);
    }

    #[test]
    fn sensitive_settings_leave_their_value_out() {
        assert_eq!(setting_detail("density", "compact"), "density = compact");
        assert!(!setting_detail("mcpToken", "abc").contains("abc"));
        assert!(!setting_detail("sshHost", "h.example").contains("h.example"));
    }
}
