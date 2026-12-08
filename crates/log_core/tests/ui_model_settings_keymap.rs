//! The Keymap, the key router, dialogs and the palette on the settings
//! view-model (task 3.8). Replaces `keymap_app_test`, `error_prone_keys_test`
//! and the routing half of `enter_steps_search_test`, `escape_dialogs_test`,
//! `row_keys_test` and `tab_keys_test` of `log_gpui` (what those do after the
//! router has chosen, step the Search, close a server dialog, switch a tab,
//! select a row, belongs to the other groups; see the deferred list).

use log_core::go_to::{RowKey, row_for_key};
use log_core::keymap::{Command, Keymap, Shortcut};
use log_core::ui_model::settings::keyboard::{DialogFlags, DialogKind, KeyAction, KeyContext, KeyInput, KeyRouter, top_dialog};
use log_core::ui_model::settings::keymap::{Recorded, record, shortcut_label_for};
use log_core::ui_model::settings::palette;

fn sc(text: &str) -> Shortcut {
    Shortcut::parse(text).unwrap()
}

fn press(keymap: &Keymap, ctx: &KeyContext, text: &str) -> KeyAction {
    let s = sc(text);
    let input = KeyInput { key: &s.key, cmd: s.cmd, shift: s.shift, alt: s.alt };
    KeyRouter::on_key(input, ctx, keymap)
}

// ─── The keymap file ─────────────────────────────────────────────────────────

#[test]
fn a_keymap_file_written_by_an_earlier_version_still_loads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keymap.json");
    std::fs::write(
        &path,
        r#"{ "shortcuts": { "search.find": ["cmd-shift-l"], "live.clear_file": ["cmd-alt-k"], "gone.command": ["cmd-q"], "view.zoom_in": ["cmd-c"] } }"#,
    )
    .unwrap();
    let keymap = Keymap::load(&path).unwrap();
    assert_eq!(keymap.command_for(&sc("cmd-shift-l")), Some(Command::ToggleSearch));
    assert_eq!(keymap.command_for(&sc("cmd-f")), None, "the user's list replaces the default");
    assert_eq!(keymap.command_for(&sc("cmd-alt-k")), Some(Command::ClearFile));
    assert_eq!(keymap.command_for(&sc("cmd-c")), None, "a fixed key is never given away");
    assert_eq!(keymap.command_for(&sc("cmd-b")), Some(Command::ToggleSidebar), "other defaults are kept");
}

#[test]
fn the_default_shortcuts_are_the_ones_the_app_shipped() {
    let keymap = Keymap::default();
    for (text, command) in [
        ("cmd-f", Command::ToggleSearch),
        ("cmd-g", Command::NextMatch),
        ("enter", Command::NextMatch),
        ("shift-enter", Command::PrevMatch),
        ("cmd-k", Command::CommandPalette),
        ("cmd-,", Command::OpenSettings),
        ("cmd-=", Command::ZoomIn),
        ("cmd--", Command::ZoomOut),
        ("cmd-0", Command::ResetZoom),
        ("cmd-p", Command::ToggleProjectSwitcher),
        ("cmd-w", Command::CloseTab),
        ("cmd-j", Command::ToggleFocusPane),
    ] {
        assert_eq!(keymap.command_for(&sc(text)), Some(command), "{text}");
    }
}

// ─── keymap_app_test ─────────────────────────────────────────────────────────

#[test]
fn a_recorded_shortcut_runs_its_command_and_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keymap.json");
    let mut keymap = Keymap::default();
    assert_eq!(record(&mut keymap, Command::ToggleSearch, sc("cmd-shift-l")), Recorded::Assigned { message: None });
    assert_eq!(keymap.command_for(&sc("cmd-shift-l")), Some(Command::ToggleSearch));

    // The window has the keyboard: the new shortcut runs the command.
    assert_eq!(press(&keymap, &KeyContext::default(), "cmd-shift-l"), KeyAction::RunCommand(Command::ToggleSearch));

    keymap.save_to(&path).unwrap();
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("cmd-shift-l"), "{saved}");
    assert_eq!(Keymap::load(&path).unwrap(), keymap, "it reads back as saved");
}

#[test]
fn a_removed_shortcut_does_nothing() {
    let mut keymap = Keymap::default();
    keymap.remove(Command::ToggleSearch, &sc("cmd-f"));
    assert_eq!(press(&keymap, &KeyContext::default(), "cmd-f"), KeyAction::Ignore);
}

#[test]
fn taking_a_shortcut_says_which_command_lost_it() {
    let mut keymap = Keymap::default();
    let Recorded::Assigned { message } = record(&mut keymap, Command::ToggleFollow, sc("cmd-f")) else { panic!("assigned") };
    let message = message.unwrap_or_default();
    assert!(message.contains("Search: Find in Log"), "{message}");
    assert!(keymap.shortcuts(Command::ToggleSearch).is_empty());
}

#[test]
fn escape_cancels_recording_and_fixed_keys_are_refused() {
    let mut keymap = Keymap::default();
    assert_eq!(record(&mut keymap, Command::ToggleFollow, sc("escape")), Recorded::Cancelled);
    assert!(keymap.is_default(Command::ToggleFollow));
    let Recorded::Assigned { message } = record(&mut keymap, Command::ToggleFollow, sc("cmd-c")) else { panic!("assigned") };
    assert!(keymap.is_default(Command::ToggleFollow));
    assert!(message.unwrap_or_default().contains("cannot be changed"));
}

#[test]
fn the_palette_shows_the_current_shortcut() {
    let mut keymap = Keymap::default();
    record(&mut keymap, Command::ToggleFollow, sc("cmd-shift-l"));
    // Live: Toggle Follow also has its default Shortcut.
    let labels: Vec<String> = keymap.shortcuts(Command::ToggleFollow).iter().map(|s| shortcut_label_for(s, true)).collect();
    assert!(labels.iter().any(|l| l == "⌘⇧L"), "{labels:?}");
    let windows: Vec<String> = keymap.shortcuts(Command::ToggleFollow).iter().map(|s| shortcut_label_for(s, false)).collect();
    assert!(windows.iter().any(|l| l == "Ctrl+Shift+L"), "{windows:?}");
    assert!(palette::list().iter().any(|c| c.action == Command::ToggleFollow));
}

// ─── error_prone_keys_test ───────────────────────────────────────────────────

#[test]
fn clear_file_has_no_default_shortcut() {
    let keymap = Keymap::default();
    assert!(keymap.shortcuts(Command::ClearFile).is_empty());
    assert_eq!(keymap.command_for(&sc("cmd-shift-k")), None);
    assert_eq!(keymap.command_for(&sc("space")), None);
}

#[test]
fn cmd_shift_k_and_space_change_nothing() {
    let keymap = Keymap::default();
    let ctx = KeyContext::default();
    assert_eq!(press(&keymap, &ctx, "cmd-shift-k"), KeyAction::Ignore);
    assert_eq!(press(&keymap, &ctx, "space"), KeyAction::Ignore);
}

// ─── enter_steps_search_test (routing) ───────────────────────────────────────

#[test]
fn enter_outside_the_field_steps_through_the_matches() {
    let keymap = Keymap::default();
    let open = KeyContext { search_open: true, ..Default::default() };
    assert_eq!(press(&keymap, &open, "enter"), KeyAction::RunCommand(Command::NextMatch), "Enter goes to the next Match");
    assert_eq!(press(&keymap, &open, "shift-enter"), KeyAction::RunCommand(Command::PrevMatch), "Shift+Enter goes back");
}

#[test]
fn enter_in_the_search_field_is_the_fields_own() {
    // One step, not one from the field and one from the window: the window
    // leaves Enter to the field while a field has the keyboard.
    let keymap = Keymap::default();
    let in_field = KeyContext { search_open: true, in_child: true, ..Default::default() };
    assert_eq!(press(&keymap, &in_field, "enter"), KeyAction::Ignore);
    assert_eq!(press(&keymap, &in_field, "shift-enter"), KeyAction::Ignore);
}

#[test]
fn enter_in_another_input_leaves_the_search_alone() {
    let keymap = Keymap::default();
    let other = KeyContext { search_open: true, in_child: true, ..Default::default() };
    assert_eq!(press(&keymap, &other, "enter"), KeyAction::Ignore);
}

#[test]
fn enter_and_space_without_a_search_do_nothing() {
    let keymap = Keymap::default();
    let ctx = KeyContext::default();
    for key in ["enter", "space", "shift-enter"] {
        assert_eq!(press(&keymap, &ctx, key), KeyAction::Ignore, "{key}");
    }
}

// ─── escape_dialogs_test (which dialog) ──────────────────────────────────────

fn escape(open: DialogFlags) -> KeyAction {
    press(&Keymap::default(), &KeyContext { dialogs: open, ..Default::default() }, "escape")
}

#[test]
fn escape_closes_the_server_form_then_the_servers_dialog() {
    let mut open = DialogFlags { servers_dialog: true, server_form: true, ..Default::default() };
    assert_eq!(escape(open), KeyAction::CloseDialog(DialogKind::ServerForm), "the form closed first");
    open.server_form = false;
    assert_eq!(escape(open), KeyAction::CloseDialog(DialogKind::ServersList));
    open.servers_dialog = false;
    assert_eq!(top_dialog(&open), None);
}

#[test]
fn escape_rejects_a_host_key_and_cancels_the_secret_dialog() {
    assert_eq!(escape(DialogFlags { host_prompt: true, ..Default::default() }), KeyAction::CloseDialog(DialogKind::HostKey));
    assert_eq!(escape(DialogFlags { secret_prompt: true, ..Default::default() }), KeyAction::CloseDialog(DialogKind::Secret));
}

#[test]
fn escape_in_a_dialog_leaves_the_search_alone() {
    let keymap = Keymap::default();
    let ctx = KeyContext { dialogs: DialogFlags { servers_dialog: true, ..Default::default() }, search_open: true, ..Default::default() };
    assert_eq!(press(&keymap, &ctx, "escape"), KeyAction::CloseDialog(DialogKind::ServersList), "not EscapeAll, which would close the Search");
}

#[test]
fn new_log_space_and_confirm_still_close_on_escape() {
    assert_eq!(escape(DialogFlags { new_space: true, ..Default::default() }), KeyAction::CloseDialog(DialogKind::NewSpace));
    // The Confirm is on top: Escape cancels it, the Servers dialog stays.
    let open = DialogFlags { servers_dialog: true, confirm: true, ..Default::default() };
    assert_eq!(escape(open), KeyAction::CloseDialog(DialogKind::Confirm));
    let open = DialogFlags { servers_dialog: true, ..Default::default() };
    assert_eq!(escape(open), KeyAction::CloseDialog(DialogKind::ServersList), "then the Servers dialog");
}

#[test]
fn find_in_log_runs_toggle_search_and_leaves_panels() {
    let keymap = Keymap::default();
    assert_eq!(press(&keymap, &KeyContext::default(), "cmd-f"), KeyAction::RunCommand(Command::ToggleSearch));
}

#[test]
fn escape_closes_the_remote_picker_and_keeps_the_new_log_space_dialog() {
    let mut open = DialogFlags { new_space: true, remote_picker: true, ..Default::default() };
    assert_eq!(escape(open), KeyAction::CloseDialog(DialogKind::RemotePicker));
    open.remote_picker = false;
    assert_eq!(escape(open), KeyAction::CloseDialog(DialogKind::NewSpace), "the dialog under it stays until the second Escape");
}

#[test]
fn the_servers_dialog_opened_from_the_picker_closes_before_it() {
    let open = DialogFlags { new_space: true, remote_picker: true, servers_dialog: true, ..Default::default() };
    assert_eq!(escape(open), KeyAction::CloseDialog(DialogKind::ServersList), "the Servers dialog, drawn on top, closes first");
}

// ─── row_keys_test ───────────────────────────────────────────────────────────

#[test]
fn keys_land_on_the_rows_in_sight_or_next_to_the_selection() {
    // 100 rows, rows 40..60 in sight.
    let land = |key, selected| row_for_key(key, selected, 40, 20, 100);
    assert_eq!(land(RowKey::Down, None), Some(40), "first row in sight");
    assert_eq!(land(RowKey::Up, None), Some(59), "last row in sight");
    assert_eq!(land(RowKey::Down, Some(10)), Some(11));
    assert_eq!(land(RowKey::Up, Some(0)), Some(0));
    assert_eq!(land(RowKey::Down, Some(99)), Some(99));
    assert_eq!(land(RowKey::PageDown, Some(50)), Some(70));
    assert_eq!(land(RowKey::PageDown, Some(95)), Some(99));
    assert_eq!(land(RowKey::PageUp, None), Some(20));
    assert_eq!(land(RowKey::PageUp, Some(5)), Some(0));
    assert_eq!(land(RowKey::Home, Some(50)), Some(0));
    assert_eq!(land(RowKey::End, None), Some(99));
    assert_eq!(row_for_key(RowKey::Down, None, 0, 20, 0), None, "no rows");
}

#[test]
fn row_keys_are_routed_to_the_rows_unless_a_field_has_the_keyboard() {
    let keymap = Keymap::default();
    let window = KeyContext::default();
    assert_eq!(press(&keymap, &window, "down"), KeyAction::MoveRow(RowKey::Down));
    assert_eq!(press(&keymap, &window, "up"), KeyAction::MoveRow(RowKey::Up));
    assert_eq!(press(&keymap, &window, "home"), KeyAction::MoveRow(RowKey::Home));
    assert_eq!(press(&keymap, &window, "end"), KeyAction::MoveRow(RowKey::End));
    let typing = KeyContext { in_child: true, ..Default::default() };
    assert_eq!(press(&keymap, &typing, "end"), KeyAction::Ignore, "row keys do nothing while typing in Search");
}

// ─── tab_keys_test (routing) ─────────────────────────────────────────────────

#[test]
fn ctrl_tab_cycles_and_cmd_9_is_the_last_tab() {
    let keymap = Keymap::default();
    let window = KeyContext::default();
    assert_eq!(press(&keymap, &window, "cmd-tab"), KeyAction::NextTab);
    assert_eq!(press(&keymap, &window, "cmd-shift-tab"), KeyAction::PrevTab);
    assert_eq!(press(&keymap, &window, "cmd-1"), KeyAction::SelectTab(1));
    assert_eq!(press(&keymap, &window, "cmd-9"), KeyAction::SelectTab(9));
}
