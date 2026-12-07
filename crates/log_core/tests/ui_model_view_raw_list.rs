//! The Raw View of read-only files is one virtualized list (openspec change
//! `line-offset-index`, task 8.1): text is selected with the mouse to copy it
//! or paint a Marker, and Search finds and reveals a Match in a later section.
//!
//! Migrated from `log_gpui/tests/raw_list_test.rs`: the pointer arrives as a
//! `RawPos` (turning a window position into one is the shell's hit-test).

use log_core::raw_view::RawLines;
use log_core::search_expr::{Matcher, parse};
use log_core::text::Text;
use log_core::ui_model::view::raw_list::{ListPointerUp, RawPos, RawRow, RawRows};
use log_core::ui_model::view::{RawSection, RawViewModel};
use std::sync::Arc;

fn sample_lines(n: usize) -> Vec<Text> {
    (1..=n).map(|i| Text::from(format!("2026-10-19 10:00:{:02} INFO line {i}", i % 60))).collect()
}

fn section(name: &str, n: usize) -> RawSection {
    RawSection {
        file_id: name.to_string(),
        display_name: name.to_string(),
        folder: None,
        lines: RawLines::Held(Arc::new(sample_lines(n))),
        breaks: Default::default(),
        editable: false,
        scratch: false,
    }
}

fn rows_of(sections: &[RawSection]) -> RawRows {
    RawRows::new(sections.iter().map(|s| (s.lines.len(), false, false, Vec::new())))
}

#[test]
fn read_only_files_are_rows_of_one_list() {
    let one = [section("a.log", 3000)];
    assert_eq!(rows_of(&one).len(), 3000, "one file: no header");
    let two = [section("a.log", 200), section("b.log", 200)];
    assert_eq!(rows_of(&two).len(), 402, "a header per section");
}

#[test]
fn a_drag_selects_text_to_paint_a_marker() {
    let sections = [section("a.log", 50)];
    let mut raw: RawViewModel = RawViewModel::new();
    // "2026-10-19 10:00:01 INFO line 1": select "INFO" on line 2 through 3.
    raw.list_pointer_down(Some(RawPos { section: 0, line: 1, byte: 20 }));
    assert!(raw.list_selecting);
    raw.list_pointer_drag(RawPos { section: 0, line: 2, byte: 24 }, |s| sections[s].lines.len());
    assert_eq!(raw.list_pointer_up(), ListPointerUp::Dragged);
    assert_eq!(raw.list_selected_text(&sections).as_deref(), Some("INFO line 2\n2026-10-19 10:00:03 INFO"));
    let (file, pieces) = raw.list_mark_pieces(&sections).expect("the pieces to paint");
    assert_eq!(file, "a.log");
    assert_eq!(pieces.iter().map(|(line, range, _)| (*line, range.clone())).collect::<Vec<_>>(), [(2, 20..31), (3, 0..24)]);
    // Painting is the color bar's (Filter, Search and Highlight, port QueryPort);
    // it clears the selection when it is done.
    raw.list_selection = None;
    assert_eq!(raw.list_selected_text(&sections), None);
}

#[test]
fn a_drag_stays_in_the_section_it_started_in() {
    let sections = [section("a.log", 5), section("b.log", 5)];
    let mut raw: RawViewModel = RawViewModel::new();
    raw.list_pointer_down(Some(RawPos { section: 0, line: 3, byte: 2 }));
    // Into the next section: the end of this one.
    raw.list_pointer_drag(RawPos { section: 1, line: 1, byte: 4 }, |s| sections[s].lines.len());
    assert_eq!(raw.list_selected_text(&sections).unwrap().lines().count(), 2, "lines 4 and 5 of the first section");
    // Back above it: the start.
    raw.list_pointer_down(Some(RawPos { section: 1, line: 3, byte: 2 }));
    raw.list_pointer_drag(RawPos { section: 0, line: 0, byte: 0 }, |s| sections[s].lines.len());
    assert_eq!(raw.list_selection.unwrap().head, RawPos { section: 1, line: 0, byte: 0 });
}

#[test]
fn a_click_is_not_a_selection_and_says_where_it_landed() {
    let mut raw: RawViewModel = RawViewModel::new();
    let at = RawPos { section: 0, line: 4, byte: 21 };
    raw.list_pointer_down(Some(at));
    assert_eq!(raw.list_pointer_up(), ListPointerUp::Click(at));
    assert_eq!(raw.list_selection, None);
    // A release with no press does nothing.
    assert_eq!(raw.list_pointer_up(), ListPointerUp::Nothing);
    // A press outside any line selects nothing.
    raw.list_pointer_down(None);
    assert!(!raw.list_selecting);
}

#[test]
fn search_finds_and_reveals_a_match_in_a_later_section() {
    let sections = [section("a.log", 200), section("b.log", 200)];
    let mut raw: RawViewModel = RawViewModel::new();
    let matcher = Matcher::compile(&parse("\"line 150\"").unwrap().unwrap());
    raw.compute_matches(&sections, Some(&matcher), true);
    assert_eq!(raw.matches.len(), 2, "one per section");
    assert_eq!(raw.match_display(), (1, 2));
    let rows = rows_of(&sections);
    // A header per section: section 0 is rows 0..=200.
    assert_eq!(rows.row(201), Some(RawRow::Header { section: 1 }));
    let first = raw.current_match().unwrap();
    assert_eq!((first.section, first.line + 1), (0, 150));

    // The next Match is the one in the second file, and its row is found.
    assert!(raw.step_match(true));
    let current = raw.current_match().unwrap();
    assert_eq!((current.section, current.line + 1), (1, 150));
    let row = rows.index_of_line(1, 149).unwrap();
    assert_eq!(rows.row(row), Some(RawRow::Line { section: 1, line: 149 }));
    // And wraps.
    assert!(raw.step_match(true));
    assert_eq!(raw.match_display(), (1, 2));
    assert!(raw.step_match(false));
    assert_eq!(raw.match_display(), (2, 2));
}

#[test]
fn without_a_search_there_are_no_matches_to_step_to() {
    let sections = [section("a.log", 20)];
    let mut raw: RawViewModel = RawViewModel::new();
    raw.compute_matches(&sections, None, true);
    assert!(!raw.step_match(true));
    assert_eq!(raw.match_display(), (0, 0));
}

#[test]
fn a_pointer_row_finds_the_nearest_line() {
    let sections = [section("a.log", 3), section("b.log", 3)];
    let rows = rows_of(&sections);
    // Row 0 is the first header: the nearest line below it.
    assert_eq!(rows.nearest_line(0), Some((0, 0)));
    // Row 4 is the second header.
    assert_eq!(rows.row(4), Some(RawRow::Header { section: 1 }));
    assert_eq!(rows.nearest_line(4), Some((1, 0)));
    // The row under a vertical offset is kept inside the list.
    assert_eq!(rows.row_index_at(-30.0, 20.0), Some(0));
    assert_eq!(rows.row_index_at(45.0, 20.0), Some(2));
    assert_eq!(rows.row_index_at(10_000.0, 20.0), Some(rows.len() - 1));
    assert_eq!(RawRows::default().row_index_at(0.0, 20.0), None);
}
