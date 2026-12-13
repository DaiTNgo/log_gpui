//! Helpers for the app's own log (`log_nsh::mcp::logbuf`) when something
//! fails: the text of an error with its kind and its causes, a once-a-while
//! gate for a failure that can repeat, and reading a small file without
//! dropping its failure silently.
//!
//! The wording of a failure line is `<operation> failed: <what> (<path or
//! name>): <error>`, for example `read settings failed: devices.json
//! (/home/u/.config/app/devices.json): PermissionDenied: ...`. The line
//! holds names, paths and counts only: never the content of a log, a
//! password, a token, a Device host or a Search text. That is why a JSON
//! error is told by [`json`] (the kind and the place), never by its
//! `Display`, which quotes the value that did not fit.

use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long [`limited`] keeps a key quiet.
const QUIET: Duration = Duration::from_secs(60);
/// How many keys [`limited`] remembers.
const KEYS: usize = 256;

/// The text of `e` with its kind (for an I/O error) and its causes, joined
/// by `: `. A cause already quoted by the error above it is not repeated.
pub fn describe(e: &(dyn Error + 'static)) -> String {
    let mut out = String::new();
    if let Some(io) = e.downcast_ref::<std::io::Error>() {
        out.push_str(&format!("{:?}: ", io.kind()));
    }
    out.push_str(&e.to_string());
    let mut cause = e.source();
    while let Some(c) = cause {
        let text = c.to_string();
        if !out.contains(&text) {
            out.push_str(": ");
            out.push_str(&text);
        }
        cause = c.source();
    }
    out
}

/// What kind of JSON error `e` is and where, without the value it quotes.
pub fn json(e: &serde_json::Error) -> String {
    format!("invalid {:?} at line {} column {}", e.classify(), e.line(), e.column())
}

/// Whether a failure told by `key` may be logged now: true the first time,
/// then not again for a minute. For a failure a loop or a repeated change
/// can hit again and again (a save on a full disk). `key` should name the
/// operation and the file, never a content.
pub fn limited(key: &str) -> bool {
    static SEEN: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
    let mut guard = SEEN.lock().unwrap_or_else(|p| p.into_inner());
    let seen = guard.get_or_insert_with(HashMap::new);
    let now = Instant::now();
    if seen.len() >= KEYS {
        seen.retain(|_, t| now.duration_since(*t) < QUIET);
        if seen.len() >= KEYS {
            return false;
        }
    }
    match seen.get(key) {
        Some(t) if now.duration_since(*t) < QUIET => false,
        _ => {
            seen.insert(key.to_owned(), now);
            true
        }
    }
}

/// The text of the file at `path`; None when there is none or it cannot be
/// read. A file that is not there is normal and stays quiet; any other
/// failure is logged as a warning (`what` names the file's role, such as
/// "settings").
pub fn read_text(path: &Path, what: &str) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            if limited(&format!("read {what} {}", path.display())) {
                log::warn!("read {what} failed: {} ({}): {}", file_name(path), path.display(), describe(&e));
            }
            None
        }
    }
}

/// The JSON file at `path` as a `T`; `T::default()` when there is none.
/// A file that cannot be read or does not parse is logged as a warning (the
/// next save would replace it, so the line is what a bug report needs).
pub fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path, what: &str) -> T {
    let Some(text) = read_text(path, what) else { return T::default() };
    serde_json::from_str(&text).unwrap_or_else(|e| {
        log::warn!("read {what} failed: {} ({}): {}; using the defaults", file_name(path), path.display(), json(&e));
        T::default()
    })
}

/// The last part of `path`, for a line that also gives the whole path.
pub fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describe_gives_kind_and_causes_once() {
        let inner = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        let outer = std::io::Error::other(inner);
        let text = describe(&outer);
        assert!(text.starts_with("Other: "), "{text}");
        assert_eq!(text.matches("denied").count(), 1, "{text}");
    }

    #[test]
    fn json_error_does_not_quote_the_value() {
        let e = serde_json::from_str::<u16>("\"10.0.0.5\"").unwrap_err();
        let text = json(&e);
        assert!(!text.contains("10.0.0.5"), "{text}");
        assert!(text.contains("line 1"), "{text}");
    }

    #[test]
    fn limited_lets_a_key_through_once() {
        assert!(limited("fail-test-key-a"));
        assert!(!limited("fail-test-key-a"));
        assert!(limited("fail-test-key-b"));
    }

    #[test]
    fn a_bad_json_file_is_read_as_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("x.json");
        std::fs::write(&f, "{not json").unwrap();
        let v: Vec<u8> = read_json(&f, "test");
        assert!(v.is_empty());
        assert!(read_json::<Vec<u8>>(&dir.path().join("none.json"), "test").is_empty());
    }
}
