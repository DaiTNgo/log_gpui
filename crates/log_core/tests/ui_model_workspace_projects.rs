//! The Project switcher, creating, removing and renaming Projects, and which
//! sidebar rows are open (`ui_model::workspace::{projects, sidebar, rename}`).

use log_core::ui_model::FieldEvent;
use log_core::ui_model::workspace::projects::{ProjectsModel, can_remove_project, create_new_project, rename_project};
use log_core::ui_model::workspace::rename::{RenameOutcome, RenameState, RenameTarget};
use log_core::ui_model::workspace::sidebar::Expanded;
use log_core::workspace::WorkspaceState;
use log_core::workspace::project::ProjectColorAccent;

fn state_with(names: &[&str]) -> WorkspaceState {
    let mut state = WorkspaceState::new();
    for (i, name) in names.iter().enumerate() {
        state.create_project(name, ProjectColorAccent::ALL[i % ProjectColorAccent::ALL.len()]);
    }
    state
}

fn names(state: &WorkspaceState) -> Vec<String> {
    state.projects.iter().map(|p| p.name.clone()).collect()
}

#[test]
fn opening_the_switcher_lands_on_the_active_project_and_ends_a_rename() {
    let state = state_with(&["A", "B", "C"]);
    let mut projects = ProjectsModel { renaming: Some("x".into()), rename_buffer: "typed".into(), ..Default::default() };
    assert!(projects.toggle_switcher(&state));
    assert_eq!(projects.switcher_index, state.project_index(state.active_project_id.as_deref().unwrap()).unwrap());
    assert!(projects.renaming.is_none() && projects.rename_buffer.is_empty());
    assert!(!projects.toggle_switcher(&state), "the second toggle closes it");
}

#[test]
fn choosing_a_project_closes_the_switcher_on_it() {
    let state = state_with(&["A", "B"]);
    let id = state.projects[1].id.clone();
    let mut projects = ProjectsModel { switcher_open: true, renaming: Some(id.clone()), ..Default::default() };
    projects.switched_to(&state, &id);
    assert!(!projects.switcher_open && projects.renaming.is_none());
    assert_eq!(projects.switcher_index, 1);

    projects.switcher_open = true;
    projects.renaming = Some("x".into());
    projects.chose_active();
    assert!(!projects.switcher_open && projects.renaming.is_none());
}

#[test]
fn removing_a_project_keeps_the_cursor_inside_the_switcher() {
    let mut state = state_with(&["A", "B", "C"]);
    let mut projects = ProjectsModel { switcher_index: 2, ..Default::default() };
    let id = state.projects[2].id.clone();
    state.remove_project(&id);
    projects.removed(&state);
    assert_eq!(projects.switcher_index, 1);
}

#[test]
fn the_last_project_cannot_be_removed() {
    assert!(!can_remove_project(&state_with(&["Only"])));
    assert!(can_remove_project(&state_with(&["A", "B"])));
}

#[test]
fn a_new_project_is_named_after_the_free_name() {
    let mut state = state_with(&["Work"]);
    create_new_project(&mut state);
    create_new_project(&mut state);
    create_new_project(&mut state);
    let names = names(&state);
    assert_eq!(names[1], "New Project");
    assert_eq!(names[2], "New Project 3", "numbered from the count of Projects");
    assert_eq!(names[3], "New Project 4");
    assert_eq!(state.active_project().unwrap().name, "New Project 4", "the new Project opens");
}

#[test]
fn blank_names_do_not_rename() {
    let mut state = state_with(&["Work"]);
    let id = state.projects[0].id.clone();
    rename_project(&mut state, &id, "   ");
    assert_eq!(names(&state), ["Work"]);
    rename_project(&mut state, &id, "  Ops ");
    assert_eq!(names(&state), ["Ops"]);
}

#[test]
fn the_rename_buffer_takes_one_character_at_a_time_and_commits_trimmed() {
    let mut state = state_with(&["Work"]);
    let id = state.projects[0].id.clone();
    let mut projects = ProjectsModel::default();
    projects.begin_rename(&id);
    for key in [" ", "O", "p", "s", "enter", " "] {
        projects.push_char(key);
    }
    assert_eq!(projects.rename_buffer, " Ops ", "a key with a name is not text");
    projects.commit_rename(&mut state);
    assert_eq!(names(&state), ["Ops"]);
    assert!(projects.renaming.is_none() && projects.rename_buffer.is_empty());

    // Nothing typed: the name stays.
    projects.begin_rename(&id);
    projects.commit_rename(&mut state);
    assert_eq!(names(&state), ["Ops"]);
}

#[test]
fn sidebar_rows_toggle_and_all_projects_open_or_close_together() {
    let state = state_with(&["A", "B"]);
    let mut expanded = Expanded::default();
    expanded.toggle("space-1");
    assert!(expanded.contains("space-1"));
    expanded.toggle("space-1");
    assert!(expanded.is_empty());

    expanded.toggle_all_projects(&state);
    assert_eq!(expanded.len(), 2, "none was open: all open");
    expanded.toggle_all_projects(&state);
    assert!(expanded.is_empty(), "some were open: all close");
}

#[test]
fn a_rename_commits_on_enter_and_on_blur_only_after_it_had_focus() {
    let target = RenameTarget::Project { id: "p".into() };

    let state = RenameState::begin(target.clone(), "Work");
    assert_eq!(state.field.value(), "Work");
    assert_eq!(state.field.selection(), 0..4, "all of the name is selected");

    // Blur before the field took the focus changes nothing.
    let (kept, outcome) = state.field_event(FieldEvent::Blur);
    assert_eq!(outcome, RenameOutcome::Pending);
    let mut state = kept.expect("the rename goes on");

    state.field.edited("Ops", 3..3);
    let (kept, outcome) = state.clone().field_event(FieldEvent::PressEnter { shift: false });
    assert!(kept.is_none());
    assert_eq!(outcome, RenameOutcome::Commit { target: target.clone(), name: "Ops".into() });

    state.focused();
    let (kept, outcome) = state.field_event(FieldEvent::Blur);
    assert!(kept.is_none());
    assert_eq!(outcome, RenameOutcome::Commit { target, name: "Ops".into() });
}

#[test]
fn typing_does_not_end_a_rename() {
    let state = RenameState::begin(RenameTarget::Project { id: "p".into() }, "Work");
    let (kept, outcome) = state.field_event(FieldEvent::Change);
    assert!(kept.is_some());
    assert_eq!(outcome, RenameOutcome::Pending);
}
