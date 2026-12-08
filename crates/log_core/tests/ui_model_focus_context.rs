//! The context sidebar (openspec change `sidebar-and-selection-actions`): the
//! Inspector pinned under a splitter, the size kept with the session, folded
//! sections, the Inspector's fields and what its header says. Moved from
//! `log_gpui/tests/context_sidebar_test.rs` (task 3.6).

use log_core::ui_model::Rect;
use log_core::ui_model::focus::State;
use log_core::ui_model::focus::context::{
    InspectorField, columns_summary, drag_context_width, drag_inspector_split, filter_summary, highlights_summary,
    inspector_copy_text, reset_context_width,
};
use log_core::workspace::state::{
    CONTEXT_SIDEBAR_WIDTH, ContextSection, ContextSidebarLayout, ContextSidebarState, InspectorMode,
    MAX_CONTEXT_SIDEBAR_WIDTH, MIN_CONTEXT_SIDEBAR_WIDTH,
};

#[test]
fn the_width_and_the_splitter_keep_their_limits() {
    let mut layout = ContextSidebarLayout::default();
    layout.set_width(100.0);
    assert_eq!(layout.width, MIN_CONTEXT_SIDEBAR_WIDTH);
    layout.set_width(2000.0);
    assert_eq!(layout.width, MAX_CONTEXT_SIDEBAR_WIDTH);
    layout.set_inspector_height(10.0, 600.0);
    assert_eq!(layout.inspector_height(600.0), 120.0);
    layout.set_inspector_height(590.0, 600.0);
    assert_eq!(layout.inspector_height(600.0), 480.0);
}

#[test]
fn columns_start_collapsed() {
    assert!(ContextSidebarState::default().is_collapsed(ContextSection::Columns));
}

#[test]
fn a_session_without_the_layout_reads_with_the_defaults_and_keeps_a_new_one() {
    let old: log_core::workspace::session::SessionManifest =
        serde_json::from_str(r#"{"version":5,"active_project_id":null,"projects":[]}"#).unwrap();
    assert_eq!(old.context_layout, ContextSidebarLayout::default());
    let mut ws = old.into_workspace();
    ws.context_layout.set_width(400.0);
    ws.context_layout.inspector_mode = InspectorMode::Raw;
    let saved =
        serde_json::to_string(&log_core::workspace::session::SessionManifest::from_workspace(&ws)).unwrap();
    let back: log_core::workspace::session::SessionManifest = serde_json::from_str(&saved).unwrap();
    assert_eq!(back.context_layout.width, 400.0);
    assert_eq!(back.context_layout.inspector_mode, InspectorMode::Raw);
}

// The GPUI test `the_inspector_stays_in_sight_when_a_long_form_opens` asserted
// with `debug_bounds` that the splitter ends above the bottom of the window. The
// rule behind it is the clamp the two tests below check (the splitter keeps the
// Inspector between its minimum and the sidebar's height minus the minimum).

#[test]
fn dragging_the_splitter_keeps_both_parts_in_sight() {
    // A body 600 high starting at window y 100: it ends at 700.
    let body = Rect::new(900.0, 100.0, 300.0, 600.0);
    let mut layout = ContextSidebarLayout::default();
    // Dragged to the very top: the Inspector takes all but the minimum above.
    drag_inspector_split(&mut layout, body, 0.0);
    assert_eq!(layout.inspector_height(600.0), 480.0);
    // Dragged to the very bottom: the Inspector keeps its minimum.
    drag_inspector_split(&mut layout, body, 10_000.0);
    assert_eq!(layout.inspector_height(600.0), 120.0);
    // In between: the Inspector is what lies under the splitter.
    drag_inspector_split(&mut layout, body, 400.0);
    assert_eq!(layout.inspector_height(600.0), 300.0);
}

#[test]
fn a_body_too_short_for_two_parts_keeps_the_split_it_had() {
    let mut layout = ContextSidebarLayout::default();
    let before = layout.inspector_share;
    drag_inspector_split(&mut layout, Rect::new(0.0, 0.0, 300.0, 200.0), 50.0);
    assert_eq!(layout.inspector_share, before);
}

#[test]
fn dragging_the_edge_sets_the_width_from_the_right_edge_of_the_body() {
    let body = Rect::new(0.0, 0.0, 1200.0, 800.0);
    let mut layout = ContextSidebarLayout::default();
    assert!(drag_context_width(&mut layout, body, 900.0));
    assert_eq!(layout.width, 300.0);
    assert!(drag_context_width(&mut layout, body, 1190.0));
    assert_eq!(layout.width, MIN_CONTEXT_SIDEBAR_WIDTH);
    // Not measured yet: nothing changes.
    let before = layout.width;
    assert!(!drag_context_width(&mut layout, Rect::default(), 900.0));
    assert_eq!(layout.width, before);
    reset_context_width(&mut layout);
    assert_eq!(layout.width, CONTEXT_SIDEBAR_WIDTH);
}

#[test]
fn the_shortcut_folds_a_showing_section_and_opens_a_hidden_one() {
    let mut state = State::new();
    // Hidden sidebar: the shortcut opens it with the section expanded.
    state.toggle_or_reveal_context_section(ContextSection::Highlights, true);
    assert!(state.context_sidebar.visible);
    assert!(!state.context_sidebar.is_collapsed(ContextSection::Highlights));
    // Showing: the shortcut folds the section.
    state.toggle_or_reveal_context_section(ContextSection::Highlights, true);
    assert!(state.context_sidebar.is_collapsed(ContextSection::Highlights));
    // No log file tab: the sidebar is not shown, so the shortcut reveals.
    state.toggle_or_reveal_context_section(ContextSection::Filter, false);
    assert!(!state.context_sidebar.is_collapsed(ContextSection::Filter));
    state.toggle_context_section(ContextSection::Filter);
    assert!(state.context_sidebar.is_collapsed(ContextSection::Filter));
    state.reveal_context_section(ContextSection::Filter);
    assert!(!state.context_sidebar.is_collapsed(ContextSection::Filter));
}

fn field(key: &str, label: &str, value: &str) -> InspectorField {
    InspectorField { key: key.into(), label: label.into(), value: value.into() }
}

#[test]
fn the_inspector_copies_the_fields_or_the_stored_text() {
    let fields = vec![field("timestamp", "Timestamp", "2026-10-18 08:01:00"), field("level", "Level", "ERROR")];
    assert_eq!(
        inspector_copy_text(InspectorMode::Fields, &fields, Some("raw")).as_deref(),
        Some("Timestamp: 2026-10-18 08:01:00\nLevel: ERROR")
    );
    assert_eq!(inspector_copy_text(InspectorMode::Raw, &fields, Some("raw")).as_deref(), Some("raw"));
    // No fields: the stored text, as Fields mode has nothing to show.
    assert_eq!(inspector_copy_text(InspectorMode::Fields, &[], Some("raw")).as_deref(), Some("raw"));
    assert_eq!(inspector_copy_text(InspectorMode::Fields, &[], None), None);
}

#[test]
fn the_section_headers_summarise_their_bodies() {
    assert_eq!(filter_summary(0, false), None);
    assert_eq!(filter_summary(2, false).as_deref(), Some("2 active"));
    assert_eq!(filter_summary(2, true).as_deref(), Some("2 active · paused"));
    assert_eq!(highlights_summary(0, 0), None);
    assert_eq!(highlights_summary(1, 1).as_deref(), Some("1 rule"));
    assert_eq!(highlights_summary(3, 3).as_deref(), Some("3 rules"));
    assert_eq!(highlights_summary(3, 1).as_deref(), Some("1 of 3 on"));
    assert_eq!(columns_summary(0, 0, 4), None);
    assert_eq!(columns_summary(2, 5, 3).as_deref(), Some("2 of 8 shown"));
}
