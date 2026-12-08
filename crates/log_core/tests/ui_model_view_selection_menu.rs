//! The Selection Menu (openspec change `sidebar-and-selection-actions`):
//! selecting text opens nothing; a right-click opens one menu to copy, paint,
//! filter and make a rule from what it landed on.
//!
//! Migrated from `log_gpui/tests/selection_menu_test.rs`. A right-click is an
//! explicit target here (what a pointer lands on is the shell's hit-test).
//! The items that act on the color bar, Highlights and Filter go through
//! ports of group 3.4, so those tests wait for join step J (listed in the
//! report); what the menu offers and says is tested here.

use log_core::filter::FilterState;
use log_core::text_selection::{TextPos, TextSelection};
use log_core::ui_model::view::ViewState;
use log_core::ui_model::view::cells::{Hit, TextCell};
use log_core::ui_model::view::marking::{LinePiece, selection_pieces};
use log_core::ui_model::view::selection_menu::{
    CellValue, MenuItem, MenuSource, SelectionTarget, cell_target, cell_value, click_inside_selection, condition_label,
    everywhere_of_pieces, items, short_text,
};
use log_core::ui_model::viewport::Point;

const LINES: [&str; 5] = [
    "2026-10-19 10:00:01 [INFO] [API] open conn-7f3a",
    "2026-10-19 10:00:02 [ERROR] [DB] request timeout",
    "2026-10-19 10:00:03 [WARN] [API] slow conn-7f3a",
    "2026-10-19 10:00:04 [ERROR] [API] reset by peer",
    "2026-10-19 10:00:05 [DEBUG] [DB] pool ok",
];

/// Select `text` in row `row`.
fn select(view: &mut ViewState, row: usize, text: &str) {
    let start = LINES[row].find(text).expect("text on the row");
    view.text_selection = Some(TextSelection::new(TextPos::new(row, start), TextPos::new(row, start + text.len())));
}

fn target(source: MenuSource) -> SelectionTarget<&'static str> {
    SelectionTarget::new(source, Point::new(10.0, 10.0))
}

fn labels(target: &SelectionTarget<&'static str>, custom: Option<bool>) -> Vec<String> {
    items(target, custom)
        .into_iter()
        .map(|i| if i == MenuItem::Separator { "-".to_string() } else { i.label() })
        .collect()
}

#[test]
fn a_drag_in_the_parsed_view_selects_and_opens_nothing() {
    let mut view: ViewState = ViewState::default();
    view.start_text_selection(Some(TextPos::new(0, 25)));
    view.drag_text_selection(Some(TextPos::new(0, 34)));
    assert!(view.finish_text_selection());
    assert!(view.text_selection.is_some(), "the text stays selected to copy");
    assert!(!view.selecting);
    assert_eq!(view.selection_menu, None, "no menu opened by selecting");
}

#[test]
fn a_plain_click_leaves_no_selection() {
    let mut view: ViewState = ViewState::default();
    view.start_text_selection(Some(TextPos::new(0, 5)));
    assert!(view.finish_text_selection());
    assert_eq!(view.text_selection, None);
    assert!(!view.finish_text_selection(), "nothing was being selected");
}

#[test]
fn the_selected_text_is_copied_one_line_per_row() {
    let mut view: ViewState = ViewState::default();
    select(&mut view, 0, "conn-7f3a");
    assert_eq!(view.selected_text(LINES.len(), |p| Some(LINES[p].to_string())).as_deref(), Some("conn-7f3a"));
    // Across rows: the end of one, the start of the next.
    let start = LINES[0].find("conn").unwrap();
    view.text_selection = Some(TextSelection::new(TextPos::new(0, start), TextPos::new(1, 19)));
    let text = view.selected_text(LINES.len(), |p| Some(LINES[p].to_string())).unwrap();
    assert_eq!(text, "conn-7f3a\n2026-10-19 10:00:02");
    // No selection, nothing to copy.
    view.text_selection = None;
    assert_eq!(view.selected_text(LINES.len(), |p| Some(LINES[p].to_string())), None);
}

#[test]
fn the_pieces_of_a_selection_are_one_per_line() {
    let mut view: ViewState = ViewState::default();
    select(&mut view, 0, "conn-7f3a");
    let pieces = selection_pieces(view.text_selection, |row| Some((row, LINES[row].len())));
    let start = LINES[0].find("conn").unwrap();
    assert_eq!(pieces, [LinePiece { entry_ix: 0, range: start..start + 9 }]);
    assert_eq!(selection_pieces(None, |row| Some((row, 1))), []);
}

#[test]
fn mark_here_and_highlight_everywhere_are_offered_for_a_selection() {
    let mut t = target(MenuSource::Parsed);
    t.text = Some("conn-7f3a".into());
    t.mark = Some("mark-selection");
    t.everywhere = Some("conn-7f3a".into());
    assert_eq!(labels(&t, None), ["Copy", "-", "Mark here", "Highlight everywhere", "Color…"]);
    // Nothing to highlight everywhere (more than one line, or only space).
    t.everywhere = None;
    assert_eq!(labels(&t, None), ["Copy", "-", "Mark here", "Color…"]);
}

#[test]
fn the_filter_and_rule_items_name_the_condition() {
    let mut t = target(MenuSource::Parsed);
    t.cell = Some(CellValue { column: "level".into(), value: "ERROR".into(), whole: true });
    t.rule = true;
    assert_eq!(
        labels(&t, Some(false)),
        ["Show only level = ERROR", "Hide level = ERROR", "Highlight rows where level = ERROR…"]
    );
    // A custom value (a piece of a cell, MESSAGE, or too many values to tick).
    t.cell = Some(CellValue { column: "message".into(), value: "timeout".into(), whole: false });
    assert_eq!(labels(&t, Some(true))[0], "Show only message contains “timeout”");
    // No rule on TIMESTAMP: the item is left out.
    t.rule = false;
    assert_eq!(labels(&t, Some(true)).len(), 2);
}

#[test]
fn the_raw_list_menu_has_no_filter() {
    let mut t = target(MenuSource::RawList);
    t.text = Some("error".into());
    t.mark = Some("raw-mark");
    t.everywhere = Some("error".into());
    t.cell = Some(CellValue { column: "level".into(), value: "ERROR".into(), whole: true });
    let shown = labels(&t, Some(false));
    assert!(shown.iter().all(|l| !l.starts_with("Show only") && !l.starts_with("Hide")), "{shown:?}");
    assert_eq!(shown, ["Copy", "-", "Mark here", "Highlight everywhere", "Color…"]);
}

#[test]
fn the_marker_and_highlight_under_the_pointer_can_be_changed_or_removed() {
    let mut t = target(MenuSource::Parsed);
    t.marker = Some("recolor-marker");
    assert_eq!(labels(&t, None), ["Change marker color…", "Remove marker"]);
    t.highlight = Some("conn".into());
    assert_eq!(
        labels(&t, None),
        ["Change marker color…", "Remove marker", "-", "Change highlight color…", "Remove highlight"]
    );
    // Nothing under the pointer: no menu.
    assert!(labels(&target(MenuSource::Editor), None).is_empty());
}

#[test]
fn the_cell_value_follows_the_selection() {
    let line = "2026-10-19 10:00:02 [ERROR] [DB] request timeout";
    let level = line.find("ERROR").unwrap()..line.find("ERROR").unwrap() + 5;
    let message = line.find("request").unwrap()..line.len();
    // No selection: the whole value.
    let whole = cell_value(TextCell::Level, line, level.clone(), None).unwrap();
    assert_eq!((whole.column.as_str(), whole.value.as_str(), whole.whole), ("level", "ERROR", true));
    // Part of the cell: a Custom Value.
    let part = cell_value(TextCell::Level, line, level.clone(), Some(level.start..level.start + 3)).unwrap();
    assert_eq!((part.value.as_str(), part.whole), ("ERR", false));
    // Leaving the cell: nothing to filter.
    assert_eq!(cell_value(TextCell::Level, line, level.clone(), Some(level.start..message.end)), None);
    // MESSAGE: only a selected piece, never whole.
    assert_eq!(cell_value(TextCell::Message, line, message.clone(), None), None);
    let piece = cell_value(TextCell::Message, line, message.clone(), Some(message.end - 7..message.end)).unwrap();
    assert_eq!((piece.value.as_str(), piece.whole), ("timeout", false));
    // TIMESTAMP has no value to filter on.
    assert_eq!(cell_value(TextCell::Timestamp, line, 0..19, None), None);
}

#[test]
fn labels_name_the_condition() {
    let level = CellValue { column: "level".into(), value: "ERROR".into(), whole: true };
    assert_eq!(condition_label(&level, false), "level = ERROR");
    let message = CellValue { column: "message".into(), value: "timeout".into(), whole: false };
    assert_eq!(condition_label(&message, true), "message contains “timeout”");
    assert_eq!(short_text("short", 24), "short");
    assert_eq!(short_text("a-very-long-value-that-is-cut-in-the-middle", 12).chars().count(), 12);
}

#[test]
fn a_right_click_outside_the_selection_drops_it() {
    let mut view: ViewState = ViewState::default();
    select(&mut view, 0, "conn-7f3a");
    let sel = view.text_selection.unwrap();
    let start = LINES[0].find("conn").unwrap();
    assert!(click_inside_selection(&sel, TextPos::new(0, start + 2)));
    assert!(!click_inside_selection(&sel, TextPos::new(0, 3)));
    assert!(!click_inside_selection(&sel, TextPos::new(2, start + 2)));
}

#[test]
fn highlight_everywhere_wants_one_line_of_real_text() {
    let one = [(2usize, 20..31usize, "2026-10-19 10:00:01 INFO line 1".to_string())];
    assert_eq!(everywhere_of_pieces(&one).as_deref(), Some("INFO line 1"));
    // A range past the end of the line: nothing, not a panic.
    assert_eq!(everywhere_of_pieces(&[(1, 5..50, "short".to_string())]), None);
    let ok = [(1usize, 0..4usize, "INFO line".to_string())];
    assert_eq!(everywhere_of_pieces(&ok).as_deref(), Some("INFO"));
    // Several lines: no.
    assert_eq!(everywhere_of_pieces(&[ok[0].clone(), ok[0].clone()]), None);
    // Only whitespace: no.
    assert_eq!(everywhere_of_pieces(&[(1, 0..2, "  x".to_string())]), None);
}

#[test]
fn the_cell_to_filter_comes_from_where_the_pointer_landed() {
    use log_core::model::{LogEntry, LogLevel};
    // An entry built without spans shows its fields as they are, so the whole
    // line is the Raw cell: no value, no rule.
    let entry = LogEntry::new(0, 0.0, String::new(), String::new(), LogLevel::Unknown, String::new(), "a line".into());
    let (cell, rule) = cell_target(Hit::Text { cell: TextCell::Raw, x: 0.0 }, &entry, 0, false, &[], None);
    assert_eq!((cell, rule), (None, false));
    // The Source Column offers its value, when there is one.
    let (cell, rule) = cell_target(Hit::Source, &entry, 0, false, &[], Some("app.log"));
    assert_eq!(cell, Some(CellValue { column: "source".into(), value: "app.log".into(), whole: true }));
    assert!(rule);
    let (cell, rule) = cell_target(Hit::Source, &entry, 0, false, &[], Some(""));
    assert_eq!((cell, rule), (None, false));
    // With a selection, the Source Column offers nothing.
    let (cell, _) = cell_target(Hit::Source, &entry, 0, true, &[], Some("app.log"));
    assert_eq!(cell, None);
}

#[test]
fn a_filter_from_a_selection_adds_in_the_same_mode_and_replaces_in_the_other() {
    let mut f = FilterState::new();
    f.apply_from_selection("level", "ERROR", false, false);
    f.apply_from_selection("level", "WARN", false, false);
    assert_eq!(f.column("level").unwrap().values, ["error", "warn"]);
    assert!(!f.column("level").unwrap().hide);
    // Hide replaces the "show only" condition.
    f.apply_from_selection("level", "DEBUG", false, true);
    let c = f.column("level").unwrap();
    assert_eq!((c.values.as_slice(), c.hide), (&["debug".to_string()][..], true));
    // A piece of a value is a Custom Value.
    f.apply_from_selection("message", "timeout", true, false);
    assert_eq!(f.column("message").unwrap().custom, ["timeout"]);
}
