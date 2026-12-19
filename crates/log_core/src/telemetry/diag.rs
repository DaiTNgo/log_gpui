//! What went wrong reading telemetry, grouped by field and reason, each
//! group with the first line it happened on: nothing broken is hidden.

use super::convert::Reason;
use super::model::Src;
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Level {
    /// The record was dropped, or a value of it was unreadable.
    Error,
    /// The value was read after a fix (base64 id, number for a string).
    Warning,
}

/// One problem on one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagHit {
    /// The field it is about, as shown ("trace id", "status", "line").
    pub field: &'static str,
    pub reason: Reason,
    pub level: Level,
    pub src: Src,
}

impl DiagHit {
    pub fn error(field: &'static str, reason: Reason, src: Src) -> Self {
        DiagHit { field, reason, level: Level::Error, src }
    }

    pub fn warning(field: &'static str, reason: Reason, src: Src) -> Self {
        DiagHit { field, reason, level: Level::Warning, src }
    }
}

/// How many field names a reader may bring in before the rest are "other field".
const FIELD_NAMES_MAX: usize = 256;

/// A field name a reader gave (a Reader Plugin's text), as diagnostics keep
/// field names: kept once for the life of the app, so past
/// [`FIELD_NAMES_MAX`] distinct names the rest are "other field".
pub fn field_label(name: &str) -> &'static str {
    use std::sync::Mutex;
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = names.iter().find(|n| **n == name) {
        return n;
    }
    if names.len() >= FIELD_NAMES_MAX {
        return "other field";
    }
    let n: &'static str = Box::leak(name.to_string().into_boxed_str());
    names.push(n);
    n
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagGroup {
    pub field: &'static str,
    pub reason: Reason,
    pub level: Level,
    pub count: u64,
    /// The first line it happened on (the earliest, whatever order lines came in).
    pub first: Src,
}

impl fmt::Display for DiagGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.field, self.reason)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Diagnostics {
    groups: Vec<DiagGroup>,
    index: HashMap<(&'static str, Reason, Level), usize>,
}

impl Diagnostics {
    pub fn add(&mut self, hit: DiagHit) {
        self.add_count(hit, 1);
    }

    /// Counts `hit` `n` times.
    pub fn add_count(&mut self, hit: DiagHit, n: u64) {
        if n == 0 {
            return;
        }
        let key = (hit.field, hit.reason.clone(), hit.level);
        match self.index.get(&key) {
            Some(&i) => {
                let g = &mut self.groups[i];
                g.count += n;
                g.first = g.first.min(hit.src);
            }
            None => {
                self.index.insert(key, self.groups.len());
                self.groups.push(DiagGroup { field: hit.field, reason: hit.reason, level: hit.level, count: n, first: hit.src });
            }
        }
    }

    pub fn extend(&mut self, hits: impl IntoIterator<Item = DiagHit>) {
        for h in hits {
            self.add(h);
        }
    }

    /// The groups, most frequent first.
    pub fn groups(&self) -> Vec<DiagGroup> {
        let mut g = self.groups.clone();
        g.sort_by(|a, b| b.count.cmp(&a.count).then(a.first.cmp(&b.first)));
        g
    }

    pub fn count(&self, level: Level) -> u64 {
        self.groups.iter().filter(|g| g.level == level).map(|g| g.count).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }
}
