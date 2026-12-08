//! Where a scratch file is edited in the Raw View, how an edit is saved after
//! a pause, and what the Raw View forgets of a file.
//!
//! Migrated from `log_gpui/tests/raw_scratch_stack_test.rs` (which sections
//! are editors and which the list) and the scratch-save part of
//! `scratch_disk_test.rs`. Runs on `TestApp` with a fake clock, so it needs
//! the `testing` feature: `cargo test -p log_core --features testing`.
#![cfg(feature = "testing")]

use log_core::raw_view::RawLines;
use log_core::ui_model::Cx;
use log_core::ui_model::testing::TestApp;
use log_core::ui_model::testing::TestModel;
use log_core::ui_model::view::raw_view::{SCRATCH_SAVE_DEBOUNCE, sections_editable};
use log_core::ui_model::view::{RawViewModel, ViewState};
use log_core::workspace::log_space::{ImportSource, LogSpaceKind};
use std::path::Path;
use std::time::Duration;

/// A model holding just the Raw View: what a scratch file's edits touch.
struct RawOnly {
    view: ViewState,
    /// What was written to disk: `(file, text)`.
    written: Vec<(String, String)>,
}

impl TestModel for RawOnly {
    fn open(_dir: &Path, _cx: &mut Cx<Self>) -> Self {
        Self { view: ViewState::default(), written: Vec::new() }
    }
    fn create_log_space(&mut self, _: &str, _: LogSpaceKind, _: &[ImportSource], _: &mut Cx<Self>) {}
    fn set_warm_tab_budget_mb(&mut self, _: usize) {}
}

impl RawOnly {
    /// The editor of `file` changed its text: what `AppView::on_scratch_edited`
    /// does (`schedule_scratch_save`), on the model.
    fn typed(&mut self, file: &str, text: &str, cx: &mut Cx<Self>) {
        let generation = self.view.raw.on_edited(file, text.to_string());
        let file = file.to_string();
        cx.after(SCRATCH_SAVE_DEBOUNCE, move |m, cx| {
            if m.view.raw.save_is_due(&file, generation) {
                m.flush(cx);
            }
        })
        .detach();
    }

    fn flush(&mut self, cx: &mut Cx<Self>) {
        for file in self.view.raw.take_unsaved() {
            if let Some(text) = self.view.raw.texts.get(&file).cloned() {
                self.written.push((file, text));
            }
        }
        cx.notify();
    }
}

#[test]
fn a_scratch_space_with_one_file_is_edited_in_its_raw_view() {
    assert!(sections_editable(true, false, 1));
}

#[test]
fn a_scratch_space_with_several_files_is_a_read_only_list() {
    assert!(!sections_editable(true, false, 3), "edited one at a time, in a File View");
    // An imported file is never edited here.
    assert!(!sections_editable(false, false, 1));
    assert!(!sections_editable(false, true, 1));
}

#[test]
fn edit_opens_the_file_alone_in_its_raw_view() {
    // Its File View shows the one file: editable even though the space has several.
    assert!(sections_editable(true, true, 1));
}

#[test]
fn a_second_file_turns_the_editor_into_the_list() {
    assert!(sections_editable(true, false, 1));
    assert!(!sections_editable(true, false, 2), "the editor is dropped, the list shows both");
}

#[test]
fn an_edit_is_saved_after_a_pause_and_not_before() {
    let mut app: TestApp<RawOnly> = TestApp::open();
    app.run(|m, cx| m.typed("a", "first", cx));
    assert!(app.model.view.raw.edited.contains("a"), "to be parsed again once saved");
    assert!(app.model.view.raw.unsaved.contains("a"));
    app.advance(SCRATCH_SAVE_DEBOUNCE - Duration::from_millis(1));
    assert!(app.model.written.is_empty(), "left alone for less than the pause");
    app.advance(Duration::from_millis(1));
    assert_eq!(app.model.written, [("a".to_string(), "first".to_string())]);
    assert!(app.model.view.raw.unsaved.is_empty());
    assert!(app.model.view.raw.edited.contains("a"), "still to parse: saved, not yet read again");
}

#[test]
fn typing_again_restarts_the_pause() {
    let mut app: TestApp<RawOnly> = TestApp::open();
    app.run(|m, cx| m.typed("a", "one", cx));
    app.advance(Duration::from_millis(400));
    app.run(|m, cx| m.typed("a", "one two", cx));
    app.advance(Duration::from_millis(400));
    assert!(app.model.written.is_empty(), "the first pause was superseded");
    app.advance(Duration::from_millis(100));
    assert_eq!(app.model.written, [("a".to_string(), "one two".to_string())], "one write, of the last text");
}

#[test]
fn what_was_saved_is_parsed_again_and_what_is_not_waits() {
    let mut raw: RawViewModel = RawViewModel::new();
    raw.on_edited("saved", "x".into());
    raw.on_edited("waiting", "y".into());
    raw.unsaved.remove("saved");
    assert_eq!(raw.take_edited_saved(), ["saved"]);
    assert!(raw.edited.contains("waiting"), "kept until it is saved");
    assert!(!raw.edited.contains("saved"));
}

#[test]
fn forgetting_a_file_drops_its_text_but_keeps_what_is_not_saved_marked() {
    let mut raw: RawViewModel = RawViewModel::new();
    raw.on_edited("a", "typed".into());
    assert!(matches!(raw.held_lines("a"), Some(RawLines::Held(lines)) if lines.len() == 1));
    raw.forget_state("a");
    assert!(!raw.texts.contains_key("a"), "no copy of the text is kept");
    assert!(raw.held_lines("a").is_none());
    assert!(!raw.edited.contains("a"));
    assert!(raw.unsaved.contains("a"), "unsaved stays marked, to be written");
}

#[test]
fn the_split_lines_of_a_typed_text_are_cached_until_it_changes() {
    let mut raw: RawViewModel = RawViewModel::new();
    raw.on_edited("a", "one\ntwo".into());
    let (Some(RawLines::Held(a)), Some(RawLines::Held(b))) = (raw.held_lines("a"), raw.held_lines("a")) else { panic!() };
    assert!(std::sync::Arc::ptr_eq(&a, &b), "split once");
    raw.on_edited("a", "one\ntwo\nthree".into());
    let Some(RawLines::Held(c)) = raw.held_lines("a") else { panic!() };
    assert_eq!(c.len(), 3);
}
