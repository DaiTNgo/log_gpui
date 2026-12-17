//! Changing the Row Order of a Log Space, and the direction a Rotation
//! Chain's numbers count (openspec change `row-order`). The Log Space menu
//! calls [`set_row_order`] and [`set_rotation_numbering`]; both keep the
//! choice with the Log Space (`SpaceEntry::row_order`, `rotation_numbering`,
//! saved across restarts) and rebuild what is shown.
//!
//! - A Live Log Space is built again at once, from the order its lines came
//!   in (Received), by time or by file; the line at the top of the view and
//!   the selected line stay, and Follow goes to the newest row of the new
//!   order (`live::switch_row_order`).
//! - A Static Log Space is read again from its files, through the same read a
//!   change of Log Format makes, which orders the rows by the Row Order the
//!   entry now holds. A Static Log Space no tab has open only keeps the choice.

use crate::saved::{SpaceEntry, SpaceKind};
use crate::state::{Plan, Ws};
use log_core::row_order::{RotationNumbering, RowOrder};
use std::rc::Rc;

/// The name of the environment variable that gives a new Live Log Space
/// another Row Order than Received when none is kept with it: `time` or
/// `file`. For tests that read a merged timeline, and for trying the old
/// behavior; the Log Space menu is the way a user changes it.
pub const ENV_LIVE_ORDER: &str = "LOG_NSH_LIVE_ROW_ORDER";

/// What [`ENV_LIVE_ORDER`] says: `value` is its content (None: not set).
fn parse_live_default(value: Option<&str>) -> RowOrder {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("time") => RowOrder::Time,
        Some("file") => RowOrder::File,
        _ => RowOrder::default_for(true),
    }
}

/// The Row Order a Live Log Space has when none is kept with it: Received,
/// unless [`ENV_LIVE_ORDER`] says another.
pub fn live_default() -> RowOrder {
    parse_live_default(std::env::var(ENV_LIVE_ORDER).ok().as_deref())
}

/// The Log Space `id` is ordered by `order` from now on. Returns `false` when
/// there is no such Log Space, or its kind cannot have `order` (Received is
/// for a Live Log Space, Auto for a Static one: [`RowOrder::allowed`]);
/// nothing changes then.
pub fn set_row_order(w: Ws, id: u64, order: RowOrder) -> bool {
    let Some((kind, shown)) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| (e.kind, e.loaded.is_some()))) else { return false };
    let live = kind == SpaceKind::Live;
    if !order.allowed(live) {
        return false;
    }
    if live {
        keep(w, id, move |e| e.row_order = Some(order));
        // Built again now (a Live Log Space no tab reads has none to show: it builds when read).
        crate::live::switch_row_order(w, id, order);
        return true;
    }
    reread_static(w, id, shown, Rc::new(move |e: &SpaceEntry| change(e, |e| e.row_order = Some(order))));
    true
}

/// The numbers of a Rotation Chain in Log Space `id` count the way `numbering`
/// says (`app.log.2` older than `app.log.1`, or newer). Returns `false` when
/// there is no such Log Space. A Live Log Space has no Rotation Chain: the
/// choice is only kept. A Static one is read again, which puts its chains in
/// the new order.
pub fn set_rotation_numbering(w: Ws, id: u64, numbering: RotationNumbering) -> bool {
    let Some((kind, shown)) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| (e.kind, e.loaded.is_some()))) else { return false };
    if kind == SpaceKind::Live {
        keep(w, id, move |e| e.rotation_numbering = numbering);
        return true;
    }
    reread_static(w, id, shown, Rc::new(move |e: &SpaceEntry| change(e, |e| e.rotation_numbering = numbering)));
    true
}

/// `e` as `f` changes it.
fn change(e: &SpaceEntry, f: impl FnOnce(&mut SpaceEntry)) -> Option<SpaceEntry> {
    let mut e = e.clone();
    f(&mut e);
    Some(e)
}

/// `f` changes the entry of Log Space `id` (which is saved).
fn keep(w: Ws, id: u64, f: impl FnOnce(&mut SpaceEntry)) {
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == id) {
            f(e);
        }
    });
}

/// A Static Log Space takes the change `plan` makes to its entry: read again
/// from its files when a tab shows it (`Ws::load_planned` keeps the change
/// with it, and with any other change made while it reads); else the entry
/// only keeps it, and the next opening reads it so.
fn reread_static(w: Ws, id: u64, shown: bool, plan: Plan) {
    if shown {
        w.load_planned(id, false, plan);
        return;
    }
    keep(w, id, |e| {
        if let Some(next) = plan(e) {
            *e = next;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_environment_names_a_live_default_and_anything_else_is_received() {
        assert_eq!(parse_live_default(None), RowOrder::Received);
        assert_eq!(parse_live_default(Some("time")), RowOrder::Time);
        assert_eq!(parse_live_default(Some(" Time ")), RowOrder::Time);
        assert_eq!(parse_live_default(Some("file")), RowOrder::File);
        // Auto is not for a Live Log Space.
        assert_eq!(parse_live_default(Some("auto")), RowOrder::Received);
        assert_eq!(parse_live_default(Some("")), RowOrder::Received);
    }
}
