//! The labels of the status bar (`ui_model::workspace::status_bar`), from
//! the old `status_bar_test.rs` of `log_gpui`.

use log_core::count::format_count;
use log_core::ui_model::workspace::status_bar::{StatusBarInput, labels};

#[test]
fn format_count_groups_thousands() {
    assert_eq!(format_count(0), "0");
    assert_eq!(format_count(999), "999");
    assert_eq!(format_count(1_000), "1,000");
    assert_eq!(format_count(12_345), "12,345");
    assert_eq!(format_count(1_200_000), "1,200,000");
}

#[test]
fn the_status_bar_shows_the_line_count() {
    let input = StatusBarInput { line_count: 1_400, ..Default::default() };
    assert!(labels(&input).contains(&"1,400 lines".to_string()));
}

#[test]
fn with_nothing_selected_and_no_focus_only_the_count_shows() {
    let input = StatusBarInput { line_count: 400, ..Default::default() };
    assert_eq!(labels(&input), vec!["400 lines".to_string()]);
}

#[test]
fn a_selected_line_shows_its_number_before_the_count() {
    let input = StatusBarInput { current_line: Some((1_234, None)), line_count: 1_400, ..Default::default() };
    assert_eq!(labels(&input), ["Ln 1,234", "1,400 lines"]);
}

#[test]
fn in_a_space_of_several_files_the_line_names_its_file() {
    let input = StatusBarInput {
        current_line: Some((1, Some("a.log".into()))),
        line_count: 6,
        several_files: true,
        ..Default::default()
    };
    assert_eq!(labels(&input)[0], "a.log · Ln 1");
}

#[test]
fn the_focus_count_shows_while_the_focus_pane_lists_lines() {
    let shown = StatusBarInput { line_count: 1_200, focus_lines: Some(111), ..Default::default() };
    assert!(labels(&shown).contains(&"111 lines in Focus".to_string()));
    let one = StatusBarInput { focus_lines: Some(1), ..Default::default() };
    assert!(labels(&one).contains(&"1 line in Focus".to_string()), "singular for one line");
    let hidden = StatusBarInput { line_count: 1_200, ..Default::default() };
    assert!(!labels(&hidden).iter().any(|l| l.contains("Focus")));
}

#[test]
fn a_deleted_static_file_is_told_by_name_only_among_several() {
    let one = StatusBarInput { deleted_files: vec!["a.log".into()], ..Default::default() };
    assert_eq!(labels(&one), ["0 lines", "File deleted"]);
    let several = StatusBarInput { deleted_files: vec!["a.log".into(), "b.log".into()], several_files: true, ..Default::default() };
    assert_eq!(labels(&several), ["0 lines", "a.log deleted", "b.log deleted"]);
}

#[test]
fn an_archive_being_read_comes_last() {
    let input = StatusBarInput { focus_lines: Some(2), reading_archive: true, ..Default::default() };
    assert_eq!(labels(&input).last().unwrap(), "Reading archive…");
}
