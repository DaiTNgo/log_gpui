//! What the Focus Pane says while it lists no lines, the Match counter, and
//! the notices of copying and saving its lines. Moved from
//! `log_gpui/tests/focus_pane_notice_test.rs` and `focus_export_test.rs`
//! (task 3.6).

use log_core::focus::FocusPaneNotice;
use log_core::search::SearchState;
use log_core::ui_model::focus::pane::{copied_notice, match_counter_label, saved_notice};

#[test]
fn notice_for_empty_pane() {
    assert_eq!(FocusPaneNotice::for_empty_pane(None, false, false), FocusPaneNotice::Hint);
    assert_eq!(
        FocusPaneNotice::for_empty_pane(Some("tmeout"), false, false),
        FocusPaneNotice::NoMatches { expression: "tmeout".into(), filtering: false }
    );
    assert_eq!(FocusPaneNotice::for_empty_pane(None, true, true), FocusPaneNotice::FilterExcludesAll);
    // Filter leaves no line: that is the cause even with a Search Expression.
    assert_eq!(FocusPaneNotice::for_empty_pane(Some("db"), true, true), FocusPaneNotice::FilterExcludesAll);
    assert_eq!(
        FocusPaneNotice::for_empty_pane(Some("db"), true, false),
        FocusPaneNotice::NoMatches { expression: "db".into(), filtering: true }
    );
}

#[test]
fn counter_tells_no_search_from_no_matches() {
    assert_eq!(SearchState::counter_label(false, (0, 0)), "–");
    assert_eq!(SearchState::counter_label(true, (0, 0)), "0/0");
    assert_eq!(SearchState::counter_label(true, (2, 5)), "2/5");
}

#[test]
fn the_notice_names_its_cause_and_offers_to_clear_the_filter() {
    // `search_with_no_matches_says_so` / `filter_excluding_every_line_offers_clear_filter`,
    // the parts that do not need an open view.
    let none = FocusPaneNotice::NoMatches { expression: "tmeout".into(), filtering: false };
    assert!(none.title().contains("tmeout"), "{}", none.title());
    assert!(!none.offers_clear_filter());
    assert!(FocusPaneNotice::FilterExcludesAll.offers_clear_filter());
    assert!(!FocusPaneNotice::Hint.offers_clear_filter());
}

#[test]
fn the_counter_shows_how_far_a_scan_is() {
    // Nothing searched for.
    assert_eq!(match_counter_label(false, (0, 0), None), "–");
    // No matches yet, no scan.
    assert_eq!(match_counter_label(true, (0, 0), None), "0/0");
    assert_eq!(match_counter_label(true, (1, 1), None), "1/1");
    // A scan at a quarter: the total so far and how far the scan is.
    assert_eq!(match_counter_label(true, (3, 7), Some((25, 100))), "3/7 · 25%");
    // A scan of nothing shows no percentage.
    assert_eq!(match_counter_label(true, (0, 0), Some((0, 0))), "0/0");
}

#[test]
fn copying_says_how_many_lines() {
    assert_eq!(copied_notice(3), "Copied 3 lines");
    assert_eq!(copied_notice(1), "Copied 1 line");
    assert_eq!(copied_notice(1234), "Copied 1,234 lines");
    assert_eq!(copied_notice(0), "The Focus Pane lists no lines");
}

#[test]
fn saving_says_where_or_why_not() {
    let path = std::path::Path::new("/tmp/app-focus.log");
    assert_eq!(saved_notice(2, Ok(path)), "Saved 2 lines to /tmp/app-focus.log");
    assert_eq!(saved_notice(1, Ok(path)), "Saved 1 line to /tmp/app-focus.log");
    assert_eq!(saved_notice(2, Err("disk full".into())), "Could not save: disk full");
}
