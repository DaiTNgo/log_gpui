//! The New Log Space dialog (`ui_model::workspace::new_space`): from the old
//! `new_space_dialog_test.rs` of `log_gpui`, the cases about its model. The ones
//! that go through the remote picker, key routing or the drawn layout stay
//! there (they need `AppView`, or are about layout).

use log_core::ui_model::workspace::new_space::{NewSpaceModel, StartSaved};
use log_core::workspace::new_space::{LiveCounts, NewLogSpaceForm, NewSpaceKind};
use log_core::workspace::project::{Project, ProjectColorAccent};
use log_core::workspace::WorkspaceState;

fn project() -> Project {
    let mut state = WorkspaceState::new();
    state.create_project("Work", ProjectColorAccent::ALL[0]).clone()
}

fn dialog() -> NewSpaceModel {
    NewSpaceModel::new(NewLogSpaceForm::new(), NewSpaceKind::Scratch)
}

fn write(dir: &tempfile::TempDir, name: &str) -> String {
    let path = dir.path().join(name);
    std::fs::write(&path, "one\n").unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn the_dialog_opens_on_scratch_with_its_name() {
    let project = project();
    let mut d = dialog();
    d.refresh_suggested_name(&project, None);
    assert_eq!(d.kind, NewSpaceKind::Scratch);
    assert_eq!(d.form.name, "Scratch");
    assert!(d.form.can_create(NewSpaceKind::Scratch, 0, &project));
    assert_eq!(d.form.create_label(NewSpaceKind::Scratch, LiveCounts::default()), "Create");
    assert_eq!(d.take_pending_name().as_deref(), Some("Scratch"), "the field shows it at the next render, once");
    assert_eq!(d.take_pending_name(), None);
}

#[test]
fn the_first_file_names_the_log_space_until_a_name_is_typed() {
    let project = project();
    let dir = tempfile::tempdir().unwrap();
    let mut d = dialog();
    d.refresh_suggested_name(&project, None);

    let folder = dir.path().join("checkout");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("a.log"), "one\n").unwrap();
    d.add_paths(&[folder.to_string_lossy().into_owned()]);
    d.refresh_suggested_name(&project, None);
    assert_eq!(d.kind, NewSpaceKind::Static, "files dropped or chosen are local files");
    assert_eq!(d.form.name, "checkout", "a folder gives its own name");

    // A name already there is kept when another file comes.
    d.add_paths(&[write(&dir, "b.log")]);
    d.refresh_suggested_name(&project, None);
    assert_eq!(d.form.name, "checkout");

    // Emptied by hand: it is suggested again.
    d.name_typed("");
    d.refresh_suggested_name(&project, None);
    assert_eq!(d.form.name, "checkout");
}

#[test]
fn the_name_follows_the_kind_until_one_is_typed() {
    let project = project();
    let dir = tempfile::tempdir().unwrap();
    let mut d = dialog();
    d.add_paths(&[write(&dir, "api.log")]);
    d.refresh_suggested_name(&project, None);
    assert_eq!(d.form.name, "api");

    assert!(d.set_kind(NewSpaceKind::Scratch));
    d.refresh_suggested_name(&project, None);
    assert_eq!(d.form.name, "Scratch");
    assert!(d.set_kind(NewSpaceKind::Static));
    d.refresh_suggested_name(&project, None);
    assert_eq!(d.form.name, "api");

    d.name_typed("Checkout");
    d.set_kind(NewSpaceKind::Scratch);
    d.refresh_suggested_name(&project, None);
    assert_eq!(d.form.name, "Checkout", "a typed name stays");
    assert!(!d.set_kind(NewSpaceKind::Scratch), "the same kind is no change");
}

#[test]
fn a_remote_file_names_a_fresh_live_dialog() {
    let project = project();
    let mut d = dialog();
    d.set_kind(NewSpaceKind::Live);
    d.refresh_suggested_name(&project, Some("/var/log/nginx/access.log".into()));
    assert_eq!(d.form.name, "access");
}

#[test]
fn a_local_file_comes_before_the_remote_ones_in_the_live_name() {
    let project = project();
    let dir = tempfile::tempdir().unwrap();
    let mut d = dialog();
    d.set_kind(NewSpaceKind::Live);
    d.add_live_paths(&[write(&dir, "local.log")]);
    d.refresh_suggested_name(&project, Some("/var/log/nginx/access.log".into()));
    assert_eq!(d.form.name, "local");
}

#[test]
fn the_static_and_live_lists_are_kept_apart() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = dialog();
    d.add_paths(&[write(&dir, "a.log")]);
    assert_eq!((d.form.files.len(), d.live_form.files.len()), (1, 0));

    d.set_kind(NewSpaceKind::Live);
    d.add_live_paths(&[write(&dir, "b.log")]);
    assert_eq!((d.form.files.len(), d.live_form.files.len()), (1, 1));
    d.set_kind(NewSpaceKind::Static);
    d.set_kind(NewSpaceKind::Live);
    assert_eq!((d.form.files.len(), d.live_form.files.len()), (1, 1), "back and forth keeps both lists");

    let counts = d.live_counts(2, 1, 0);
    assert_eq!(counts, LiveCounts { local: 1, files: 2, globs: 1, commands: 0 });
    assert_eq!(counts.total(), 4);

    d.remove_live_file(0);
    assert!(d.live_form.files.is_empty());
    d.remove_file(0);
    assert!(d.form.files.is_empty());
    assert_eq!(d.local_first, None, "an emptied list suggests nothing");
}

#[test]
fn the_kind_switch_steps_and_stops_at_its_ends() {
    let mut d = dialog();
    let first = NewSpaceKind::from_index(0).unwrap();
    d.set_kind(first);
    assert_eq!(d.stepped_kind(-1), Some(first), "before the first it stays on it");
    assert_eq!(d.stepped_kind(1).unwrap().index(), 1);
    d.set_kind(NewSpaceKind::from_index(1).unwrap());
    assert_eq!(d.stepped_kind(1).unwrap().index(), 2);
    assert_eq!(d.stepped_kind(-1), Some(first));
    let last = (0..).map_while(NewSpaceKind::from_index).last().unwrap();
    d.set_kind(last);
    assert_eq!(d.stepped_kind(1), None, "no kind after the last");
    assert!(!d.set_kind(last), "stepping onto the same kind changes nothing");
}

#[test]
fn a_starting_time_is_saved_cleared_or_refused() {
    let mut d = dialog();
    let key = ("srv".to_string(), "/var/log/api.log".to_string());
    assert_eq!(d.save_start(), None, "nothing is edited");

    d.edit_start(key.clone(), "web:/var/log/api.log".into(), String::new());
    assert_eq!(d.start_edit.as_ref().unwrap().label, "web:/var/log/api.log");
    d.start_typed("not a time at all");
    assert!(d.start_edit.as_ref().unwrap().error().is_some(), "Save is off");
    assert_eq!(d.save_start(), None);
    assert!(d.start_edit.is_some(), "the edit stays open");

    d.start_typed(" 2h ");
    assert!(d.start_edit.as_ref().unwrap().error().is_none());
    assert_eq!(d.save_start(), Some(StartSaved::Set { key: key.clone(), text: "2h".into() }));
    assert!(d.start_edit.is_none());

    // An empty field reads the last lines again.
    d.edit_start(key.clone(), "web:/var/log/api.log".into(), "2h".into());
    d.start_typed("  ");
    assert_eq!(d.save_start(), Some(StartSaved::Cleared { key: key.clone() }));

    d.edit_start(key, "x".into(), String::new());
    d.cancel_start();
    assert!(d.start_edit.is_none());
}
