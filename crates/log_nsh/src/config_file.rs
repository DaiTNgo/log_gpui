//! The app's own small files in its config folder (`picker::config_dir`):
//! where one is, reading it, and writing it whole (the folder made first; a
//! failure logged, not dropped). And the escaping of a text kept in a field
//! of a tab-separated line.

use std::path::{Path, PathBuf};

/// Where the config file `name` is.
pub fn path(name: &str) -> PathBuf {
    crate::picker::config_dir().join(name)
}

/// What the config file `name` holds (None: there is none, or it cannot be read).
pub fn read(name: &str) -> Option<String> {
    log_core::fail::read_text(&path(name), name)
}

/// Replaces the config file `name` with `text`, whole.
pub fn write(name: &str, text: &str) {
    write_to(&path(name), text);
}

/// Replaces the file `f` with `text`, whole, making its folder first. A
/// failure is logged.
pub fn write_to(f: &Path, text: &str) {
    let made = match f.parent() {
        Some(d) if !d.as_os_str().is_empty() => std::fs::create_dir_all(d),
        _ => Ok(()),
    };
    if let Err(e) = made.and_then(|()| log_core::fs_util::write_atomic(f, text.as_bytes())) {
        // A save on every change of a setting repeats while the disk is full.
        if log_core::fail::limited(&format!("write {}", f.display())) {
            log::warn!("write config file failed: {} ({}): {}", log_core::fail::file_name(f), f.display(), log_core::fail::describe(&e));
        }
    }
}

/// A text with no tab or line break in it (`\\`, `\t`, `\n`, `\r`), for a
/// field of a tab-separated line.
pub fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

/// The text `esc` gave `s` for.
pub fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esc_round_trips_and_keeps_old_text() {
        for s in ["", "plain", "a\tb\nc\rd\\e", "trailing\\", "\\t literal"] {
            assert_eq!(unesc(&esc(s)), s);
            assert!(!esc(s).contains(['\t', '\n', '\r']));
        }
        // Lines written before `\r` was escaped read as they did.
        assert_eq!(unesc("a\\\\b\\tc\\nd"), "a\\b\tc\nd");
        assert_eq!(unesc("end\\"), "end\\");
    }
}
