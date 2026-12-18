//! The Warm Tab Budget (spec `memory-budget`, rule 44): a tab left keeps
//! its Log Space's Line Indexes (`SpaceEntry::loaded`) as a Warm Tab while
//! every Warm Tab together fits in the budget (Settings › Memory,
//! `warmBudget`, in MB); past it, the tab left longest ago becomes a Dormant
//! Tab, its lines let go, until the rest fits. 0 makes a tab Dormant as
//! soon as it is left. A Dormant Tab is read again when chosen, as when the
//! app opened (`Ws::open_entry`). The same for Static and Live Log Spaces.
//!
//! What a Log Space keeps is estimated, not measured: [`LINE_BYTES`] per
//! line of its Line Index (the merged rows), plus the text a Live one holds
//! in memory (`live::held_bytes`): only a Local Live File's (and a Browser
//! Console's or a Logcat's). A Remote File's and a Remote Command's text is
//! on disk in its Remote Cache (rule 43), so such a tab counts as a Static
//! one of as many lines (live-remote-cache decision 9).
//!
//! A Log Space that reads now (`live::reads_now`: shown, on Watch, with a
//! Remote Command, an Agent Tab being called) is never Warm. Warm is per
//! Log Space: a Log Space and its File Views share their lines. An Agent
//! Tab left between calls counts as any tab left (live-tab-watch decision
//! 6); its View stays whole while its lines go.

use crate::state::*;
use nsh_core::prelude::*;
use std::cell::RefCell;

/// What one line of a Line Index is taken to keep in memory: where it
/// starts, its time, level, Parent Line and Generation, and its Filter
/// values (the spec's 3,000,000 lines ≈ 90 MB).
pub const LINE_BYTES: u64 = 30;

thread_local! {
    /// The Warm Log Spaces, the one left longest ago first.
    static LEFT: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// The Warm Tab Budget, in bytes.
fn budget(w: Ws) -> u64 {
    w.set.prefs.with_untracked(|p| p.number("warmBudget")).saturating_mul(1024 * 1024)
}

/// What the Log Space `id` is taken to keep in memory now (0: not read).
pub fn estimate(w: Ws, id: u64) -> u64 {
    let lines = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).and_then(|e| e.loaded.as_ref().map(|s| s.len() as u64))).unwrap_or(0);
    lines * LINE_BYTES + crate::live::held_bytes(id)
}

/// Whether the Log Space `id` is a Warm Tab now (left, its lines kept).
#[allow(dead_code)] // not read yet: an Agent Tab's call tells it read nothing by `live::call::begin`
pub fn is_warm(id: u64) -> bool {
    LEFT.with(|l| l.borrow().contains(&id))
}

/// Works out which Log Spaces are Warm (read, with a tab, reading nothing
/// now) and lets those past the budget go Dormant, the one left longest ago
/// first.
pub fn check(w: Ws) {
    let tabbed: Vec<u64> = w.tabs.with_untracked(|v| v.iter().map(|t| t.space).collect());
    // Read: its lines are built, or a Live one follows (its first lines may not be built yet).
    let read: Vec<u64> = w.spaces.with_untracked(|v| v.iter().filter(|e| e.loaded.is_some() || crate::live::is_live(w, e.id)).map(|e| e.id).collect());
    let warm_now: Vec<u64> = read.into_iter().filter(|id| tabbed.contains(id) && crate::live::reads_now(w, *id).is_none()).collect();
    let order = LEFT.with(|l| {
        let mut l = l.borrow_mut();
        l.retain(|id| warm_now.contains(id));
        for id in &warm_now {
            if !l.contains(id) {
                l.push(*id);
            }
        }
        l.clone()
    });
    let budget = budget(w);
    let mut sizes: Vec<(u64, u64)> = order.iter().map(|&id| (id, estimate(w, id))).collect();
    let mut total: u64 = sizes.iter().map(|(_, n)| n).sum();
    while total > budget || (budget == 0 && !sizes.is_empty()) {
        let (id, n) = sizes.remove(0);
        total -= n;
        LEFT.with(|l| l.borrow_mut().retain(|x| *x != id));
        log::info!("Log Space {id} went Dormant: Warm Tabs keep ~{} MB, past the Warm Tab Budget of {} MB", (total + n) / (1024 * 1024), budget / (1024 * 1024));
        w.go_dormant(id);
    }
}

/// [`check`] once the change under way is done (a tab shown, left, closed
/// or put on Watch; the budget changed).
pub fn check_soon(w: Ws) {
    w.root.run(|| set_timeout(std::time::Duration::ZERO, move || check(w)));
}

/// Called once, by the root component: checks when the tab shown, the
/// tabs (Watch among them) or the Warm Tab Budget change.
pub fn install(w: Ws) {
    effect(move || {
        let _ = w.shown_tab_tracked();
        w.tabs.with(|_| ());
        let _ = w.set.prefs.with(|p| p.number("warmBudget"));
        untracked(|| check_soon(w));
    });
}
