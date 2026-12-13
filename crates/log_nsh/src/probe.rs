//! Counters for tests (`testing` builds only, nothing in the app): which
//! rows of the Main View and the Focus Pane were built, and how many times
//! `Space::parsed` was called. Kept per thread; [`take`] reads the threads
//! that draw rows (the UI thread, which a headless app runs on a thread of
//! its own) and the caller's, not the reads of other threads (Search and
//! Filter work off the UI thread; other tests run beside).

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
