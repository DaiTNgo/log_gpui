//! Live state of the app (task 3.7a): what `local_hold_menu_test` and
//! `live_controls_test` asserted through a window, on `LiveRuntime`.
//! Run with `--features testing`.
#![cfg(feature = "testing")]

use log_core::live::{SourceStatus, StatusTone};
use log_core::ui_model::sources::live::{LiveRuntime, TopAnchor};
use log_core::ui_model::testing::FakeLive;

/// A local file with a running source, as a Live Log Space holds it.
fn runtime_with_local_file() -> (LiveRuntime, String, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut live = FakeLive::files(dir.path(), &[("a", 0)], 30);
    let mut runtime = LiveRuntime::new();
    runtime.attach_source("a", "a.log", live.sources[0].handle(), false, false);
    (runtime, "a".into(), dir)
}

#[test]
fn a_local_file_has_no_hold_info() {
    let (runtime, id, _dir) = runtime_with_local_file();
    assert!(runtime.sources.contains_key(&id), "it is followed live");
    assert!(!runtime.is_live_remote_file(&id));
    assert!(runtime.hold_info(&id).is_none(), "but holds every line: nothing to load or clear");
    assert!(runtime.hold_info("unknown").is_none());
}

#[test]
fn attaching_a_source_numbers_it_and_drops_what_the_old_one_left() {
    let (mut runtime, id, dir) = runtime_with_local_file();
    let first = runtime.sources[&id].seq;
    runtime.backlog.entry(id.clone()).or_default();
    let mut live = FakeLive::files(dir.path(), &[("b", 0)], 3);
    let second = runtime.attach_source(&id, "a.log", live.sources[0].handle(), false, false);
    assert!(second > first);
    assert!(!runtime.backlog.contains_key(&id));
    assert_eq!(runtime.sources[&id].status, SourceStatus::Connecting);
}

#[test]
fn follow_and_pause_read_their_state() {
    let mut runtime = LiveRuntime::new();
    assert_eq!(runtime.control_labels(false), ("Following".into(), "Pause".into()));

    runtime.set_follow(false);
    assert_eq!(runtime.control_labels(false).0, "Follow");

    assert_eq!(runtime.control_labels(true).1, "Resume");
    assert_eq!(runtime.control_labels(false).1, "Pause");
}

#[test]
fn following_again_forgets_the_unseen_lines() {
    let mut runtime = LiveRuntime::new();
    runtime.set_follow(false);
    runtime.unseen = 12;
    runtime.set_follow(false);
    assert_eq!(runtime.unseen, 12, "off keeps the count");
    runtime.set_follow(true);
    assert_eq!(runtime.unseen, 0);
}

#[test]
fn each_connection_state_has_its_tone() {
    assert_eq!(SourceStatus::Live.tone(), StatusTone::Good);
    assert_eq!(SourceStatus::Connecting.tone(), StatusTone::Busy);
    assert_eq!(SourceStatus::WaitingForFile.tone(), StatusTone::Busy);
    assert_eq!(SourceStatus::Reconnecting.tone(), StatusTone::Warning);
    assert_eq!(SourceStatus::NeedsSecret.tone(), StatusTone::Warning);
    assert_eq!(SourceStatus::Disconnected.tone(), StatusTone::Bad);
    assert_eq!(SourceStatus::AuthFailed.tone(), StatusTone::Bad);
    assert_eq!(SourceStatus::Error("x".into()).tone(), StatusTone::Bad);
}

#[test]
fn the_top_anchor_keeps_its_pixel_offset_wherever_its_row_moved() {
    let line = log_core::focus::LineRef { file_id: "a".into(), generation: 0, line: 5 };
    let anchor = TopAnchor { line, row: 5, within: 3.0, row_height: 20.0 };
    assert_eq!(anchor.offset_for(5), 103.0);
    assert_eq!(anchor.offset_for(8), 163.0, "three rows were inserted above");
}
