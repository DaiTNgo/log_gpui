//! Probes into the app, for tests and the frame probe. Two of them:
//!
//! - Row time ([`row`], [`switch_on`], [`take_row_time`]): what
//!   `bench/frame_probe.rs` measures inside the app, the time the Main View
//!   spends building its rows (reading them through the block cache and
//!   making their views). In every build, but off unless the probe switches
//!   it on: then one relaxed load per row built.
//! - Counts ([`Counts`], [`take`]; `testing` builds only, nothing in the
//!   app): which rows of the Main View and the Focus Pane were built, and
//!   how many times `Space::parsed` was called and a row's text tokenized
//!   for Syntax Color. Kept per thread; [`take`]
//!   reads the threads that draw rows (the UI thread, which a headless app
//!   runs on a thread of its own) and the caller's, not the reads of other
//!   threads (Search and Filter work off the UI thread; other tests run
//!   beside).
//!
//! And in `testing` builds, a switch for the frame probe: rows without
//! their test ids ([`without_row_ids`]), as the app is shipped.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

#[cfg(any(test, feature = "testing"))]
pub use counts::*;

static ON: AtomicBool = AtomicBool::new(false);
static ROW_NS: AtomicU64 = AtomicU64::new(0);
static ROWS: AtomicU64 = AtomicU64::new(0);
static PAINT: AtomicBool = AtomicBool::new(false);

/// Switches the row time on (the probe, before the app starts).
pub fn switch_on() {
    ON.store(true, Relaxed);
}

/// Rows of the Main View and the Focus Pane carry no test ids
/// (`grid::RowId`, and their painted Matches), as in the app shipped, in a
/// build for tests: for the frame probe and a test, which are ones.
#[cfg(any(test, feature = "testing"))]
pub fn without_row_ids() {
    NO_ROW_IDS.store(true, Relaxed);
}

/// Uses theme colors `t` from now on, as a theme chosen does (no window is
/// built again): for tests of colors in light and dark themes.
#[cfg(any(test, feature = "testing"))]
pub fn use_theme(t: &log_core::zed_theme::Tokens) {
    crate::kit::pal::apply(t);
}

#[cfg(any(test, feature = "testing"))]
static NO_ROW_IDS: AtomicBool = AtomicBool::new(false);

/// Whether rows carry their test ids (yes, unless the probe said no).
#[cfg(any(test, feature = "testing"))]
pub(crate) fn row_ids() -> bool {
    !NO_ROW_IDS.load(Relaxed)
}

/// Rows carry no test ids in the app as shipped.
#[cfg(not(any(test, feature = "testing")))]
#[inline(always)]
pub(crate) fn row_ids() -> bool {
    false
}

/// Starts the app with Text Highlights on, and Markers on many rows of no
/// shown space (the frame probe's `LOG_PROBE_PAINT=1`): what painting a
/// row costs (ticket 05 of `.scratch/nsh-core-performance`).
pub fn seed_paint() {
    PAINT.store(true, Relaxed);
}

/// Whether [`seed_paint`] was called.
pub(crate) fn paint_seeded() -> bool {
    PAINT.load(Relaxed)
}

/// Runs `f`, a row of the Main View being built, timed while the probe is on.
pub(crate) fn row<T>(f: impl FnOnce() -> T) -> T {
    if !ON.load(Relaxed) {
        return f();
    }
    let t = Instant::now();
    let out = f();
    ROW_NS.fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
    ROWS.fetch_add(1, Relaxed);
    out
}

/// The time spent building rows and how many were built since the last
/// call; both start again from zero.
pub fn take_row_time() -> (Duration, u64) {
    (Duration::from_nanos(ROW_NS.swap(0, Relaxed)), ROWS.swap(0, Relaxed))
}

#[cfg(any(test, feature = "testing"))]
mod counts {
    use std::sync::Mutex;
    use std::thread::ThreadId;

    #[derive(Default, Clone, Debug)]
    pub struct Counts {
        /// The Main View's rows built, by row.
        pub main_rows: Vec<usize>,
        /// The Focus Pane's rows built, by line (0-based).
        pub focus_rows: Vec<usize>,
        /// Calls of `Space::parsed`.
        pub parsed: usize,
        /// Calls of `Space::raw` (a line read from its file).
        pub raw: usize,
        /// Error / Warn marks of the overview ruler made (`grid::ruler`).
        pub ruler_marks: usize,
        /// Match ticks of the overview ruler made.
        pub ruler_matches: usize,
        /// Times the ruler's Error / Warn marks were made again, and its Match ticks.
        pub ruler_mark_builds: usize,
        pub ruler_match_builds: usize,
        /// A row's text tokenized for Syntax Color (`ParsedRow::message_syntax`,
        /// `line_syntax`: the Main View's and the Focus Pane's rows).
        pub row_syntax: usize,
    }

    struct Thread {
        id: ThreadId,
        /// It has drawn a row: its counts are read whoever asks.
        draws: bool,
        counts: Counts,
    }

    static THREADS: Mutex<Vec<Thread>> = Mutex::new(Vec::new());

    fn here(f: impl FnOnce(&mut Thread)) {
        let id = std::thread::current().id();
        let mut v = THREADS.lock().unwrap_or_else(|e| e.into_inner());
        let i = v.iter().position(|t| t.id == id).unwrap_or_else(|| {
            v.push(Thread { id, draws: false, counts: Counts::default() });
            v.len() - 1
        });
        f(&mut v[i]);
    }

    /// What was counted since the last `take`, on the threads that draw rows
    /// and on the caller's; they start again.
    pub fn take() -> Counts {
        let id = std::thread::current().id();
        let mut v = THREADS.lock().unwrap_or_else(|e| e.into_inner());
        let mut all = Counts::default();
        for t in v.iter_mut().filter(|t| t.draws || t.id == id) {
            let c = std::mem::take(&mut t.counts);
            all.main_rows.extend(c.main_rows);
            all.focus_rows.extend(c.focus_rows);
            all.parsed += c.parsed;
            all.raw += c.raw;
            all.ruler_marks += c.ruler_marks;
            all.ruler_matches += c.ruler_matches;
            all.ruler_mark_builds += c.ruler_mark_builds;
            all.ruler_match_builds += c.ruler_match_builds;
            all.row_syntax += c.row_syntax;
        }
        all
    }

    pub(crate) fn main_row(n: usize) {
        here(|t| {
            t.draws = true;
            t.counts.main_rows.push(n);
        });
    }

    pub(crate) fn focus_row(n: usize) {
        here(|t| {
            t.draws = true;
            t.counts.focus_rows.push(n);
        });
    }

    pub(crate) fn parsed() {
        here(|t| t.counts.parsed += 1);
    }

    /// Calls of `Space::raw` (a line read) on the threads that draw rows.
    pub(crate) fn raw() {
        here(|t| t.counts.raw += 1);
    }

    /// The ruler's Error / Warn marks made again: `n` of them.
    pub(crate) fn ruler_marks(n: usize) {
        here(|t| {
            t.draws = true;
            t.counts.ruler_mark_builds += 1;
            t.counts.ruler_marks += n;
        });
    }

    /// The ruler's Match ticks made again: `n` of them.
    pub(crate) fn ruler_matches(n: usize) {
        here(|t| {
            t.draws = true;
            t.counts.ruler_match_builds += 1;
            t.counts.ruler_matches += n;
        });
    }

    /// A row's text tokenized for Syntax Color.
    pub(crate) fn row_syntax() {
        here(|t| t.counts.row_syntax += 1);
    }

    /// Exports written, each whether it was off the UI thread (any thread).
    static EXPORTS: Mutex<Vec<bool>> = Mutex::new(Vec::new());

    pub(crate) fn export_on(off_ui: bool) {
        EXPORTS.lock().unwrap_or_else(|e| e.into_inner()).push(off_ui);
    }

    /// The exports written since the last call: for each, whether it was
    /// written off the UI thread.
    pub fn take_exports() -> Vec<bool> {
        std::mem::take(&mut *EXPORTS.lock().unwrap_or_else(|e| e.into_inner()))
    }
}
