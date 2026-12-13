//! The app's own log, kept in memory for the `app_logs` tool.
//!
//! [`install`] puts a `log::Log` in front of `env_logger`'s logger: every
//! record still goes to `env_logger` (stderr, filtered by `RUST_LOG` as
//! before), and the ones worth keeping also go into a ring of the last
//! [`CAP`] records. Kept: `info` and above from anywhere, plus `debug` from
//! `log_nsh` and `log_core`. The ring fills whether the MCP Server is on or
//! off, so turning it on shows what just happened.
//!
//! Lines logged anywhere in the app must never carry the content of the
//! user's logs, passwords or tokens: names, paths and counts only.
//!
//! [`install`] also installs a panic hook ([`install_panic_hook`]): a panic
//! on any thread becomes an `error` record with its message, source place,
//! thread and a short backtrace of this app's own frames.

use std::collections::VecDeque;
use std::sync::{Mutex, Once, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use log::{Level, LevelFilter, Log, Metadata, Record};

/// How many records the ring keeps.
pub const CAP: usize = 2_000;
/// The most records one [`query`] returns.
pub const MAX_LIMIT: usize = 500;

/// One kept record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Increases by one per kept record, from 1; never reused.
    pub seq: u64,
    /// Wall-clock time the record was logged, in milliseconds since the Unix
    /// epoch (UTC).
    pub time_ms: u64,
    pub level: Level,
    /// The record's target: its module path unless the call set another.
    pub module: String,
    pub message: String,
}

/// The ring of kept records, usable without a global logger.
#[derive(Debug)]
pub struct Ring {
    cap: usize,
    next_seq: u64,
    items: VecDeque<Entry>,
}

impl Ring {
    pub fn new(cap: usize) -> Self {
        Self { cap: cap.max(1), next_seq: 1, items: VecDeque::new() }
    }

    /// Keeps a record, dropping the oldest when full. Returns its `seq`.
    pub fn push(&mut self, time_ms: u64, level: Level, module: &str, message: String) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        if self.items.len() == self.cap {
            self.items.pop_front();
        }
        self.items.push_back(Entry { seq, time_ms, level, module: module.to_owned(), message });
        seq
    }

    /// The `seq` of the newest record ever kept; 0 when none yet.
    pub fn last_seq(&self) -> u64 {
        self.next_seq - 1
    }

    /// The records at `min_level` or more severe (`Warn` gives warn and
    /// error), whose module starts with `module_prefix` when given, with a
    /// `seq` above `after` when given. `limit` is clamped to 1..=[`MAX_LIMIT`].
    ///
    /// Always oldest first. With `after`, the first `limit` matches after it,
    /// so a reader can page forward by passing the last `seq` it got. Without
    /// `after`, the newest `limit` matches.
    pub fn query(&self, min_level: Level, module_prefix: Option<&str>, after: Option<u64>, limit: usize) -> Vec<Entry> {
        let limit = limit.clamp(1, MAX_LIMIT);
        let matches = |e: &&Entry| {
            e.level <= min_level
                && module_prefix.is_none_or(|p| e.module.starts_with(p))
                && after.is_none_or(|a| e.seq > a)
        };
        if after.is_some() {
            self.items.iter().filter(matches).take(limit).cloned().collect()
        } else {
            let mut out: Vec<Entry> = self.items.iter().rev().filter(matches).take(limit).cloned().collect();
            out.reverse();
            out
        }
    }
}

/// Whether a record goes into the ring: `info` and above, or `debug` from
/// the app's own crates.
fn kept(level: Level, target: &str) -> bool {
    level <= Level::Info || (level <= Level::Debug && (in_crate(target, "log_nsh") || in_crate(target, "log_core")))
}

fn in_crate(target: &str, krate: &str) -> bool {
    target.strip_prefix(krate).is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
}

fn ring() -> &'static Mutex<Ring> {
    static RING: OnceLock<Mutex<Ring>> = OnceLock::new();
    RING.get_or_init(|| Mutex::new(Ring::new(CAP)))
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

struct Logger {
    inner: env_logger::Logger,
}

impl Log for Logger {
    fn enabled(&self, m: &Metadata) -> bool {
        self.inner.enabled(m) || kept(m.level(), m.target())
    }

    fn log(&self, r: &Record) {
        if self.inner.matches(r) {
            self.inner.log(r);
        }
        if kept(r.level(), r.target()) {
            let message = r.args().to_string();
            if let Ok(mut ring) = ring().lock() {
                ring.push(now_ms(), r.level(), r.target(), message);
            }
        }
    }

    fn flush(&self) {
        self.inner.flush();
    }
}

/// Sets the app's logger; call once from `main` in place of
/// `env_logger::init()`. Does nothing if a logger is already set.
pub fn install() {
    let inner = env_logger::Builder::from_default_env().build();
    // Let the app's `debug` records reach the wrapper even when `RUST_LOG`
    // is stricter; `env_logger` still filters what it prints.
    let max = inner.filter().max(LevelFilter::Debug);
    if log::set_boxed_logger(Box::new(Logger { inner })).is_ok() {
        log::set_max_level(max);
    }
    install_panic_hook();
}

/// The target of the record a panic leaves.
const PANIC_TARGET: &str = "log_nsh::panic";
/// The most characters of a panic message kept.
const PANIC_MESSAGE_MAX: usize = 300;
/// The most frames of the backtrace kept.
const PANIC_FRAMES: usize = 8;

/// Makes a panic an `error` record in the ring, then runs the hook that was
/// set before (so stderr and the platform's own report are as they were).
/// Once only: a second call does nothing.
///
/// The record reads `panic: <message> at <file>:<line> on thread <name>;
/// frames: <a> < <b> ...`. The message is what the code panicked with, which
/// can quote data (a slice of a log line in an index error), so it is cut to
/// its first line, loses what sits between backticks, and is kept to
/// [`PANIC_MESSAGE_MAX`] characters ([`panic_message`]).
pub fn install_panic_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current();
            let text = panic_text(
                info.payload_as_str(),
                info.location().map(|l| (l.file(), l.line())),
                thread.name().unwrap_or("<unnamed>"),
                &our_frames(&std::backtrace::Backtrace::force_capture().to_string()),
            );
            // Never panic in the hook: a poisoned or busy ring loses the record.
            if let Ok(mut ring) = ring().try_lock() {
                ring.push(now_ms(), Level::Error, PANIC_TARGET, text);
            }
            previous(info);
        }));
    });
}

/// The line a panic leaves in the ring.
fn panic_text(payload: Option<&str>, at: Option<(&str, u32)>, thread: &str, frames: &[String]) -> String {
    let mut out = format!("panic: {}", panic_message(payload.unwrap_or("(payload is not text)")));
    if let Some((file, line)) = at {
        out.push_str(&format!(" at {file}:{line}"));
    }
    out.push_str(&format!(" on thread {thread}"));
    if !frames.is_empty() {
        out.push_str("; frames: ");
        out.push_str(&frames.join(" < "));
    }
    out
}

/// A panic message as the ring keeps it: the first line, with what is
/// between backticks (where std quotes the text it sliced) replaced by `…`,
/// and at most [`PANIC_MESSAGE_MAX`] characters.
fn panic_message(raw: &str) -> String {
    let first = raw.lines().next().unwrap_or("");
    let mut out = String::new();
    let mut quoted = false;
    for c in first.chars() {
        match (c, quoted) {
            ('`', false) => {
                quoted = true;
                out.push_str("`…`");
            }
            ('`', true) => quoted = false,
            (_, true) => {}
            (c, false) => out.push(c),
        }
    }
    if out.chars().count() > PANIC_MESSAGE_MAX {
        out = out.chars().take(PANIC_MESSAGE_MAX).collect::<String>() + "…";
    }
    out
}

/// The frames of `log_nsh` and `log_core` in a printed backtrace, innermost
/// first, as `name (file:line)` when the backtrace tells where; at most
/// [`PANIC_FRAMES`]. Frames of std, the panic machinery and other crates
/// are left out. (A build without symbols gives none.)
fn our_frames(backtrace: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut lines = backtrace.lines().peekable();
    while let Some(line) = lines.next() {
        // "  12: log_nsh::space::Space::open" (a leading `<` for a trait impl).
        let Some((_, name)) = line.trim_start().split_once(": ") else { continue };
        let bare = name.trim_start_matches('<');
        if !(bare.starts_with("log_nsh::") || bare.starts_with("log_core::")) || bare.contains("::logbuf::") {
            continue;
        }
        // Drop the hash `::h0123456789abcdef` a symbol ends with.
        let name = name.rsplit_once("::h").filter(|(_, h)| h.len() == 16).map_or(name, |(n, _)| n);
        let place = lines.peek().and_then(|l| l.trim_start().strip_prefix("at "));
        let frame = match place {
            Some(p) => {
                let p = p.rsplit_once(':').filter(|(_, c)| c.chars().all(|d| d.is_ascii_digit())).map_or(p, |(a, _)| a);
                format!("{name} ({})", p.rsplit_once("/crates/").map_or(p, |(_, rest)| rest))
            }
            None => name.to_owned(),
        };
        out.push(frame);
        if out.len() == PANIC_FRAMES {
            break;
        }
    }
    out
}

/// The kept records matching the filters; see [`Ring::query`].
pub fn query(min_level: Level, module_prefix: Option<&str>, after: Option<u64>, limit: usize) -> Vec<Entry> {
    ring().lock().map(|r| r.query(min_level, module_prefix, after, limit)).unwrap_or_default()
}

/// The `seq` of the newest kept record; 0 when none yet.
pub fn last_seq() -> u64 {
    ring().lock().map(|r| r.last_seq()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(r: &mut Ring, n: usize) {
        for i in 0..n {
            let level = if i % 3 == 0 { Level::Warn } else { Level::Info };
            let module = if i % 2 == 0 { "log_nsh::space" } else { "log_core::read" };
            r.push(i as u64, level, module, format!("m{i}"));
        }
    }

    #[test]
    fn overflow_drops_the_oldest() {
        let mut r = Ring::new(3);
        fill(&mut r, 5);
        let all = r.query(Level::Trace, None, None, 10);
        assert_eq!(all.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![3, 4, 5]);
        assert_eq!(r.last_seq(), 5);
    }

    #[test]
    fn level_filter_keeps_that_level_and_worse() {
        let mut r = Ring::new(10);
        r.push(0, Level::Error, "a", "e".into());
        r.push(0, Level::Warn, "a", "w".into());
        r.push(0, Level::Info, "a", "i".into());
        r.push(0, Level::Debug, "a", "d".into());
        let warn = r.query(Level::Warn, None, None, 10);
        assert_eq!(warn.iter().map(|e| e.message.as_str()).collect::<Vec<_>>(), vec!["e", "w"]);
        assert_eq!(r.query(Level::Debug, None, None, 10).len(), 4);
    }

    #[test]
    fn after_returns_only_newer_oldest_first() {
        let mut r = Ring::new(100);
        fill(&mut r, 10);
        let got = r.query(Level::Trace, None, Some(7), 10);
        assert_eq!(got.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![8, 9, 10]);
        // Paging forward: the first `limit` after the mark.
        let page = r.query(Level::Trace, None, Some(2), 3);
        assert_eq!(page.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![3, 4, 5]);
        assert!(r.query(Level::Trace, None, Some(10), 10).is_empty());
    }

    #[test]
    fn module_prefix_filters() {
        let mut r = Ring::new(100);
        fill(&mut r, 6);
        let got = r.query(Level::Trace, Some("log_core"), None, 10);
        assert_eq!(got.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![2, 4, 6]);
        assert!(got.iter().all(|e| e.module == "log_core::read"));
    }

    #[test]
    fn limit_is_capped_and_takes_the_newest() {
        let mut r = Ring::new(CAP);
        fill(&mut r, 800);
        let got = r.query(Level::Trace, None, None, 10_000);
        assert_eq!(got.len(), MAX_LIMIT);
        assert_eq!(got.first().unwrap().seq, 301);
        assert_eq!(got.last().unwrap().seq, 800);
        assert_eq!(r.query(Level::Trace, None, None, 0).len(), 1);
    }

    #[test]
    fn panic_hook_writes_a_record_with_file_line_and_thread() {
        install_panic_hook();
        install_panic_hook();
        let before = last_seq();
        let r = std::panic::catch_unwind(|| {
            panic!("hook-test boom");
        });
        assert!(r.is_err());
        let got: Vec<Entry> = query(Level::Error, Some(PANIC_TARGET), Some(before), MAX_LIMIT)
            .into_iter()
            .filter(|e| e.message.contains("hook-test boom"))
            .collect();
        // Once only: one record, not two.
        assert_eq!(got.len(), 1, "{got:?}");
        let m = &got[0].message;
        assert!(m.starts_with("panic: hook-test boom at "), "{m}");
        assert!(m.contains("logbuf.rs:"), "{m}");
        assert!(m.contains(" on thread "), "{m}");
        assert_eq!(got[0].level, Level::Error);
    }

    #[test]
    fn panic_message_is_one_short_line_without_quoted_text() {
        let long = "x".repeat(1000);
        let m = panic_message(&long);
        assert_eq!(m.chars().count(), PANIC_MESSAGE_MAX + 1);
        assert_eq!(panic_message("first\nsecond"), "first");
        let sliced = "byte index 3 is not a char boundary; it is inside 'é' (bytes 2..4) of `secret line text`[3..]";
        let m = panic_message(sliced);
        assert!(!m.contains("secret"), "{m}");
        assert!(m.ends_with("`…`[3..]"), "{m}");
    }

    #[test]
    fn frames_keep_only_our_crates() {
        let bt = "   0: std::backtrace::Backtrace::force_capture\n   1: log_nsh::mcp::logbuf::hook\n             at ./crates/log_nsh/src/mcp/logbuf.rs:10:5\n   2: core::panicking::panic\n   3: log_nsh::space::Space::open::h0123456789abcdef\n             at /Users/u/w/crates/log_nsh/src/space.rs:42:9\n   4: <log_core::index::Foo as core::ops::Drop>::drop\n   5: tokio::runtime::run\n";
        assert_eq!(our_frames(bt), vec!["log_nsh::space::Space::open (log_nsh/src/space.rs:42)", "<log_core::index::Foo as core::ops::Drop>::drop"]);
    }

    #[test]
    fn keeps_info_anywhere_and_debug_from_the_app() {
        assert!(kept(Level::Info, "rmcp::server"));
        assert!(kept(Level::Warn, "russh"));
        assert!(!kept(Level::Debug, "russh"));
        assert!(kept(Level::Debug, "log_nsh::space"));
        assert!(kept(Level::Debug, "log_core"));
        assert!(!kept(Level::Debug, "log_nshx"));
        assert!(!kept(Level::Trace, "log_nsh::space"));
    }
}
