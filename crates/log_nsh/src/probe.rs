//! What `bench/frame_probe.rs` measures inside the app: the time the Main
//! View spends building its rows (reading them through the block cache and
//! making their views). Off unless the probe switches it on: then one
//! relaxed load per row built.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

static ON: AtomicBool = AtomicBool::new(false);
static ROW_NS: AtomicU64 = AtomicU64::new(0);
static ROWS: AtomicU64 = AtomicU64::new(0);

/// Switches the measuring on (the probe, before the app starts).
pub fn switch_on() {
    ON.store(true, Relaxed);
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
pub fn take() -> (Duration, u64) {
    (Duration::from_nanos(ROW_NS.swap(0, Relaxed)), ROWS.swap(0, Relaxed))
}
