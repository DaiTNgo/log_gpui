//! The lines typed at a Log Terminal's prompt (openspec change
//! `terminal-log-space`, decision D10): the 100 newest, for this run of the
//! app only and never written anywhere, recalled with ↑ ↓; and the lines
//! pinned as chips, which are kept with the Log Space.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// How many typed lines a Log Terminal remembers.
pub const HISTORY_LIMIT: usize = 100;

/// Typed lines, oldest first, and where ↑ ↓ stand in them.
#[derive(Debug, Clone, Default)]
pub struct History {
    lines: VecDeque<String>,
    /// The line shown by ↑ ↓; `None`: the line being typed.
    at: Option<usize>,
    /// What was being typed when ↑ was first pressed.
    draft: String,
}

impl History {
    /// A line was sent. An empty line, or the same as the last, is not kept.
    pub fn push(&mut self, line: &str) {
        self.at = None;
        self.draft.clear();
        let line = line.trim_end();
        if line.trim().is_empty() || self.lines.back().is_some_and(|last| last == line) {
            return;
        }
        if self.lines.len() == HISTORY_LIMIT {
            self.lines.pop_front();
        }
        self.lines.push_back(line.to_string());
    }

    /// ↑: the line before the one shown, given what is typed now (kept as the
    /// draft on the first press). `None` when there is nothing older.
    pub fn up(&mut self, typed: &str) -> Option<&str> {
        let next = match self.at {
            None => {
                if self.lines.is_empty() {
                    return None;
                }
                self.draft = typed.to_string();
                self.lines.len() - 1
            }
            Some(0) => return None,
            Some(i) => i - 1,
        };
        self.at = Some(next);
        self.lines.get(next).map(String::as_str)
    }

    /// ↓: the line after the one shown, or the draft after the newest.
    pub fn down(&mut self) -> Option<&str> {
        match self.at {
            None => None,
            Some(i) if i + 1 < self.lines.len() => {
                self.at = Some(i + 1);
                self.lines.get(i + 1).map(String::as_str)
            }
            Some(_) => {
                self.at = None;
                Some(self.draft.as_str())
            }
        }
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// The lines pinned as chips, in the order they were pinned.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pins(Vec<String>);

impl Pins {
    pub fn lines(&self) -> &[String] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains(&self, line: &str) -> bool {
        self.0.iter().any(|l| l == line)
    }

    /// Pin `line`; a line already pinned is not pinned twice. Returns whether
    /// it was added.
    pub fn pin(&mut self, line: &str) -> bool {
        let line = line.trim();
        if line.is_empty() || self.contains(line) {
            return false;
        }
        self.0.push(line.to_string());
        true
    }

    pub fn unpin(&mut self, line: &str) {
        self.0.retain(|l| l != line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_and_down_walk_the_lines_and_come_back_to_the_draft() {
        let mut h = History::default();
        h.push("ls");
        h.push("npm run dev");
        assert_eq!(h.up("doc"), Some("npm run dev"));
        assert_eq!(h.up("ignored"), Some("ls"));
        assert_eq!(h.up("ignored"), None);
        assert_eq!(h.down(), Some("npm run dev"));
        assert_eq!(h.down(), Some("doc"));
        assert_eq!(h.down(), None);
    }

    #[test]
    fn empty_and_repeated_lines_are_not_kept() {
        let mut h = History::default();
        h.push("");
        h.push("   ");
        h.push("ls");
        h.push("ls");
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn only_the_newest_hundred_are_kept() {
        let mut h = History::default();
        for i in 0..150 {
            h.push(&format!("cmd {i}"));
        }
        assert_eq!(h.len(), HISTORY_LIMIT);
        assert_eq!(h.up(""), Some("cmd 149"));
        let mut last = None;
        while let Some(l) = h.up("") {
            last = Some(l.to_string());
        }
        assert_eq!(last.as_deref(), Some("cmd 50"));
    }

    #[test]
    fn sending_a_line_resets_the_walk() {
        let mut h = History::default();
        h.push("a");
        h.push("b");
        assert_eq!(h.up(""), Some("b"));
        h.push("c");
        assert_eq!(h.up(""), Some("c"));
    }

    #[test]
    fn pins_keep_order_and_ignore_duplicates() {
        let mut p = Pins::default();
        assert!(p.pin("docker logs -f api"));
        assert!(!p.pin("docker logs -f api"));
        assert!(p.pin("npm run dev"));
        assert_eq!(p.lines(), ["docker logs -f api", "npm run dev"]);
        p.unpin("docker logs -f api");
        assert_eq!(p.lines(), ["npm run dev"]);
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Pins>(&json).unwrap(), p);
    }
}
