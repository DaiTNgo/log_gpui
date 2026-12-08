//! Jumping to the next and previous row that carries a Marker (or an Error).
//!
//! Migrated from `log_gpui/tests/marker_jump_test.rs`. The search over the
//! Markers' table is the model's (`selection::find_marker`); selecting the
//! row it finds is Search's `jump_to_row` (port `QueryPort`), so the tests that
//! go through the app wait for join step J.

use log_core::keymap::{Command, Keymap, Shortcut};
use log_core::ui_model::view::selection::{NO_MARKERS_NOTICE, find_error, find_marker};

/// The positions `find_marker` visits when asked again and again, starting
/// with nothing selected.
fn walk(total: usize, marked: &[usize], forward: bool, steps: usize) -> Vec<Option<usize>> {
    let mut selected = None;
    let mut out = Vec::new();
    for _ in 0..steps {
        let found = find_marker(total, selected, forward, |pos| marked.contains(&pos));
        out.push(found);
        if found.is_some() {
            selected = found;
        }
    }
    out
}

#[test]
fn next_and_previous_marker_wrap_around() {
    // With nothing selected, the first Marker; then the next; then it wraps.
    assert_eq!(walk(30, &[3, 20], true, 3), [Some(3), Some(20), Some(3)]);
    assert_eq!(find_marker(30, Some(3), false, |p| [3, 20].contains(&p)), Some(20), "wraps back");
    // With nothing selected, "previous" is the last Marker.
    assert_eq!(walk(30, &[3, 20], false, 2), [Some(20), Some(3)]);
}

#[test]
fn a_marker_on_the_first_or_last_row_counts_with_nothing_selected() {
    assert_eq!(find_marker(10, None, true, |p| p == 0), Some(0));
    assert_eq!(find_marker(10, None, false, |p| p == 9), Some(9));
}

#[test]
fn the_selected_row_is_found_again_only_when_it_is_the_only_marker() {
    // Wraps all the way round to itself.
    assert_eq!(find_marker(5, Some(2), true, |p| p == 2), Some(2));
    assert_eq!(find_marker(5, Some(2), false, |p| p == 2), Some(2));
}

#[test]
fn with_no_markers_a_notice_says_so() {
    assert_eq!(find_marker(30, None, true, |_| false), None);
    assert_eq!(find_marker(0, None, true, |_| true), None, "no rows");
    assert_eq!(NO_MARKERS_NOTICE, "No Markers in this view");
}

#[test]
fn error_jumps_skip_the_selected_row_and_wrap() {
    let errors = [2usize, 7];
    let is_error = |p: usize| errors.contains(&p);
    assert_eq!(find_error(10, Some(2), true, is_error), Some(7));
    assert_eq!(find_error(10, Some(7), true, is_error), Some(2), "wraps");
    assert_eq!(find_error(10, Some(7), false, is_error), Some(2));
    assert_eq!(find_error(10, Some(2), false, is_error), Some(7), "wraps back");
    // With nothing selected, from the first row.
    assert_eq!(find_error(10, None, true, is_error), Some(2));
    // Only the selected row is an Error: nothing else to go to.
    assert_eq!(find_error(10, Some(2), true, |p| p == 2), None);
}

#[test]
fn marker_jumps_have_shortcuts() {
    let keymap = Keymap::default();
    assert_eq!(keymap.command_for(&Shortcut::parse("cmd-alt-down").unwrap()), Some(Command::GoNextMarker));
    assert_eq!(keymap.command_for(&Shortcut::parse("cmd-alt-up").unwrap()), Some(Command::GoPrevMarker));
}
