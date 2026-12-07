//! Floating panels, the Focus Pane's height and the text selected in it
//! (task 3.6). `floating_panel_test.rs` in `log_gpui` keeps testing the same
//! types through their old path; these tests drive them through `State`.

use log_core::text_selection::TextPos;
use log_core::ui_model::Point;
use log_core::ui_model::focus::pane::{
    PaneRelease, STATUS_BAR_HEIGHT, WINDOW_CHROME_HEIGHT, finish_resizing, focus_pane_height, reset_height,
    start_resizing, update_resize,
};
use log_core::ui_model::focus::{FloatingPanelState, PanelEdge, PanelKind, State};
use log_core::workspace::state::{DEFAULT_FOCUS_PANE_HEIGHT, FocusPaneState, MIN_FOCUS_PANE_HEIGHT};

#[test]
fn the_filter_panel_starts_closed_and_opens_by_toggling() {
    let mut s = State::new();
    assert!(!s.panel(PanelKind::Filter).open);
    s.toggle_panel(PanelKind::Filter);
    assert!(s.panel(PanelKind::Filter).open);
    s.toggle_panel(PanelKind::Filter);
    assert!(!s.panel(PanelKind::Filter).open);
}

#[test]
fn opening_the_filter_panel_closes_the_search_bar() {
    let mut s = State::new();
    s.focus.search_mut().is_open = true;
    s.toggle_panel(PanelKind::Filter);
    assert!(!s.focus.search().is_open);
    // Closing the panel leaves the Search bar as it is.
    s.focus.search_mut().is_open = true;
    s.toggle_panel(PanelKind::Filter);
    assert!(s.focus.search().is_open);
}

#[test]
fn dragging_the_title_bar_moves_the_panel() {
    let mut s = State::new();
    let start = s.panel(PanelKind::Filter);
    s.panel_begin_move(PanelKind::Filter, Point::new(400.0, 100.0));
    assert!(s.panel_gesture_move(PanelKind::Filter, Point::new(430.0, 90.0)));
    let now = s.panel(PanelKind::Filter);
    assert_eq!((now.x, now.y), (start.x + 30.0, start.y - 10.0));
    assert_eq!((now.w, now.h), (start.w, start.h));
    s.panel_gesture_end();
    assert!(!s.panel_gesture_move(PanelKind::Filter, Point::new(500.0, 500.0)), "no gesture, no change");
    assert_eq!(s.panel(PanelKind::Filter), now);
}

#[test]
fn dragging_an_edge_resizes_from_where_the_gesture_began() {
    let mut s = State::new();
    let start = s.panel(PanelKind::Filter);
    s.panel_begin_resize(PanelKind::Filter, PanelEdge::SE, Point::new(0.0, 0.0));
    s.panel_gesture_move(PanelKind::Filter, Point::new(20.0, 10.0));
    s.panel_gesture_move(PanelKind::Filter, Point::new(50.0, 30.0));
    let now = s.panel(PanelKind::Filter);
    assert_eq!((now.w, now.h), (start.w + 50.0, start.h + 30.0), "relative to the start, not to the last move");
    // Too small: the panel keeps its minimum.
    s.panel_gesture_move(PanelKind::Filter, Point::new(-10_000.0, -10_000.0));
    let now = s.panel(PanelKind::Filter);
    assert_eq!((now.w, now.h), (240.0, 160.0));
}

#[test]
fn closing_all_panels_ends_a_gesture() {
    let mut s = State::new();
    s.toggle_panel(PanelKind::Filter);
    s.panel_begin_move(PanelKind::Filter, Point::new(1.0, 1.0));
    s.close_all_panels();
    assert!(!s.panel(PanelKind::Filter).open);
    assert!(s.panel_gesture.is_none());
}

#[test]
fn an_edge_drag_matches_the_pure_rule() {
    let start = FloatingPanelState { open: true, x: 100.0, y: 100.0, w: 300.0, h: 300.0 };
    assert_eq!(PanelEdge::W.apply(&start, 40.0, 0.0), (140.0, 100.0, 260.0, 300.0));
}

#[test]
fn the_pane_gets_the_height_it_was_given_within_the_window() {
    let mut pane = FocusPaneState { visible: true, height: 300.0, is_resizing: false };
    // A tall window: the height is kept.
    assert_eq!(focus_pane_height(&pane, 1000.0, 29.0), 300.0);
    // A short window leaves the view its minimum.
    assert!(focus_pane_height(&pane, 400.0, 29.0) < 300.0);
    // Collapsed, only the strip of tabs shows.
    pane.visible = false;
    assert_eq!(focus_pane_height(&pane, 1000.0, 29.0), 29.0);
}

#[test]
fn dragging_the_handle_sizes_the_pane_from_the_pointer_to_the_status_bar() {
    let mut pane = FocusPaneState { visible: true, height: 240.0, is_resizing: false };
    start_resizing(&mut pane);
    assert!(pane.is_resizing);
    let viewport = 1000.0;
    update_resize(&mut pane, viewport - STATUS_BAR_HEIGHT - 400.0, viewport);
    assert_eq!(pane.height, 400.0);
    update_resize(&mut pane, viewport, viewport);
    assert_eq!(pane.height, MIN_FOCUS_PANE_HEIGHT, "never smaller than its minimum");
    update_resize(&mut pane, 0.0, viewport);
    assert!(pane.height <= viewport - WINDOW_CHROME_HEIGHT, "never taller than the window leaves");
    assert!(finish_resizing(&mut pane));
    assert!(!finish_resizing(&mut pane), "the session is saved once");
    reset_height(&mut pane);
    assert_eq!(pane.height, DEFAULT_FOCUS_PANE_HEIGHT);
}

#[test]
fn the_pane_opens_by_itself_once_when_something_appears_to_list() {
    let mut s = State::new();
    let mut pane = FocusPaneState::default();
    assert!(!s.note_pane_content(false, &mut pane));
    assert!(s.note_pane_content(true, &mut pane), "a Search Expression appeared: expand and save");
    assert!(pane.visible);
    // The user collapses it: it stays collapsed while the content stays.
    pane.visible = false;
    assert!(!s.note_pane_content(true, &mut pane));
    assert!(!pane.visible);
    // Nothing to list, then something again: it opens again.
    s.note_pane_content(false, &mut pane);
    assert!(s.note_pane_content(true, &mut pane));
    assert!(pane.visible);
}

#[test]
fn a_filter_or_a_search_in_any_tab_gives_the_pane_something_to_list() {
    let mut s = State::new();
    assert!(!s.pane_has_something_to_list(false));
    assert!(s.pane_has_something_to_list(true));
    s.focus.search_mut().query = "db".into();
    s.focus.search_mut().reparse();
    assert!(s.pane_has_something_to_list(false));
}

#[test]
fn a_drag_in_the_pane_selects_and_a_click_makes_the_row_current() {
    let mut s = State::new();
    // A drag from row 1 to row 3.
    s.start_pane_selection(Some(TextPos::new(1, 2)));
    assert!(s.pane_selecting);
    s.drag_pane_selection(Some(TextPos::new(3, 5)));
    assert_eq!(s.finish_pane_selection(Some(TextPos::new(3, 5))), PaneRelease::Selected);
    assert!(s.pane_selection.is_some());
    assert!(!s.pane_selecting);
    // The selected text is what the rows hold between the two points.
    let text = s.pane_selected_text(["aaaa", "bbbbbb", "cccc", "dddddd"].into_iter()).unwrap();
    assert_eq!(text, "bbbb\ncccc\nddddd");
    // A plain click: no selection, the row under the pointer becomes current.
    s.start_pane_selection(Some(TextPos::new(2, 1)));
    assert_eq!(s.finish_pane_selection(Some(TextPos::new(2, 1))), PaneRelease::Click { row: 2 });
    assert!(s.pane_selection.is_none());
    assert_eq!(s.pane_selected_text(["a", "b", "c"].into_iter()), None);
    // A release with no press in flight does nothing.
    assert_eq!(s.finish_pane_selection(Some(TextPos::new(0, 0))), PaneRelease::Idle);
}

#[test]
fn a_press_with_no_rows_under_it_clears_the_selection() {
    let mut s = State::new();
    s.start_pane_selection(Some(TextPos::new(0, 0)));
    s.start_pane_selection(None);
    assert!(s.pane_selection.is_none());
}
