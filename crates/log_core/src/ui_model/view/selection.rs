//! The selected row of the Parsed View and the jumps that move it: to the
//! next or previous row that carries a Marker, or is an Error.

/// The position of the next (`forward`) or previous row, wrapping around the
/// `total` rows shown, for which `marked` holds. With no row selected the
/// search starts just before the first row (or after the last), so that row
/// counts too. `None` when no row qualifies.
pub fn find_marker(total: usize, selected: Option<usize>, forward: bool, marked: impl Fn(usize) -> bool) -> Option<usize> {
    (1..=total).find_map(|offset| {
        let pos = match (selected, forward) {
            (Some(p), true) => (p + offset) % total,
            (Some(p), false) => (p + total - offset % total) % total,
            (None, true) => offset - 1,
            (None, false) => total - offset,
        };
        marked(pos).then_some(pos)
    })
}

/// The position of the next (or previous) Error row after the selected one
/// (the first row when none is selected), wrapping. The selected row itself
/// does not count.
pub fn find_error(total: usize, selected: Option<usize>, forward: bool, is_error: impl Fn(usize) -> bool) -> Option<usize> {
    let current = selected.unwrap_or(0);
    (1..total)
        .map(|offset| if forward { (current + offset) % total } else { (current + total - offset) % total })
        .find(|&pos| is_error(pos))
}

/// The notice when no row carries a Marker.
pub const NO_MARKERS_NOTICE: &str = "No Markers in this view";
