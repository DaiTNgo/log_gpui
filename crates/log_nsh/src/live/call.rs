//! An Agent Tab being called (live-tab-watch decision 6, ADR-0026): an
//! Agent Tab not shown and not on Watch reads nothing of its own; its Log
//! Space reads only while an MCP call runs on it ([`super::Reason::Call`]).
//! Between calls it is a Warm Tab or a Dormant Tab like the user's tab
//! left, counted in the Warm Tab Budget, its View (Search, Filter, Time
//! Range, columns, selected row, Focus Tabs) kept as it was.
//!
//! A call on one that read nothing ([`begin`] gives when it began) waits
//! until it caught up ([`caught_up`]) before it runs: a Warm Live one reads
//! on from where it stopped, a Dormant one is read again (`mcp::target`
//! does that, as `open_tab` reads one). [`end`] lets it go: it stops
//! reading, unless it reads for another reason.
//!
//! A source says nothing when it reached the end of its file, so "caught
//! up" is told by time: what it sent is all taken in and built, and
//! nothing more came for [`SETTLE`] (or for [`QUIET`] since the call began
//! when nothing came at all: a Remote File polls every half second).

use super::{BUSY, lock, reads_now, settle_reads, shared};
use crate::state::*;
use nsh_core::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Caught up: nothing more came this long after the last lines taken in.
pub const SETTLE: Duration = Duration::from_millis(300);

/// Caught up: nothing came at all this long after the call began (longer
/// than a Remote File's poll and a pump).
pub const QUIET: Duration = Duration::from_millis(1000);

thread_local! {
    /// When each Live Log Space last took in lines or a build (a pump that
    /// changed it).
    static FED: RefCell<HashMap<u64, Instant>> = RefCell::new(HashMap::new());
}

/// The Live Log Space `id` took in lines or a build now.
pub(super) fn fed(id: u64) {
    FED.with(|f| f.borrow_mut().insert(id, Instant::now()));
}

/// The Live Log Space `id` stopped reading: what it took in is forgotten.
pub(super) fn forget(id: u64) {
    FED.with(|f| f.borrow_mut().remove(&id));
}

/// The Agent Tab of View `view`, if it is open.
fn agent_tab(w: Ws, view: ViewId) -> Option<crate::saved::TabRef> {
    w.tabs.with_untracked(|v| v.iter().find(|t| !t.is_user() && t.view == view).copied())
}

/// Whether the Log Space `id` reads nothing now and has no lines: a
/// Dormant Tab (or one not read since the app started). Read again, it is
/// read from its files (a Static one) or followed again (a Live one).
pub fn is_dormant(w: Ws, id: u64) -> bool {
    w.loaded_space_untracked(id).is_none() && !untracked(|| super::is_live(w, id))
}

/// An MCP call runs on Agent Tab `view` from now on: its Log Space reads
/// until [`end`]. Some(now) when it read nothing before (a Warm or Dormant
/// Tab), so the call waits until it caught up ([`caught_up`]); None when it
/// read already (shown, on Watch, a Remote Command, another call).
pub fn begin(w: Ws, view: ViewId) -> Option<Instant> {
    let t = agent_tab(w, view)?;
    let read = reads_now(w, t.space).is_some() && !is_dormant(w, t.space);
    w.groups.called.update(|c| c.push(view));
    // It reads now: at once, not at the next tick.
    settle_reads(w);
    (!read).then(Instant::now)
}

/// The call on Agent Tab `view` ended: its Log Space stops reading unless
/// it reads for another reason (and goes Warm, or Dormant past the Warm
/// Tab Budget). Once per [`begin`].
pub fn end(w: Ws, view: ViewId) {
    let Some(i) = w.groups.called.with_untracked(|c| c.iter().position(|v| *v == view)) else { return };
    w.groups.called.update(|c| {
        c.remove(i);
    });
    settle_reads(w);
    // A Static one, or a Live one Paused already: it counts in the budget now.
    crate::warm::check_soon(w);
}

/// Whether Agent Tab `view`, called since `since` ([`begin`]), caught up:
/// its View has its Log Space's lines as built now and its Filter worked
/// out on them, and a Live one's sources read on, everything they sent
/// taken in and built, and nothing more came for a while. A tab closed
/// meanwhile waits for nothing.
pub fn caught_up(w: Ws, view: ViewId, since: Instant) -> bool {
    let Some(t) = agent_tab(w, view) else { return true };
    let Some(v) = w.view(view) else { return true };
    let Some(file) = v.file.get_untracked() else { return false };
    // The merged Log Space: the build its Log Space holds now.
    if file.part.is_none() && w.loaded_space_untracked(t.space).is_some_and(|now| !Arc::ptr_eq(&now.space, &file.space)) {
        return false;
    }
    // Its Filter worked out by its latest run (one per build taken in).
    let (key, run) = (file.key(), v.runs.pass_seq.get_untracked());
    if !v.passing.with_untracked(|p| p.as_ref().is_some_and(|p| p.space == key && p.seq() == run)) {
        return false;
    }
    // A Static one: read. A Live one: as below.
    let Some(ls) = shared(t.space) else { return true };
    let (hidden, drained) = {
        let g = lock(&ls);
        (g.hidden, g.drained())
    };
    if hidden || !drained || BUSY.with(|b| b.borrow().contains(&t.space)) {
        return false;
    }
    let now = Instant::now();
    match FED.with(|f| f.borrow().get(&t.space).copied()).filter(|at| *at >= since) {
        Some(at) => now.duration_since(at) >= SETTLE,
        None => now.duration_since(since) >= QUIET,
    }
}
