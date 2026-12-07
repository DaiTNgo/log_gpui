//! Keyboard shortcut handling: which dialog Escape closes, and what a key
//! press means in the state the app is in.
//!
//! `KeyRouter::on_key` is a decision table: it reads a snapshot of the state
//! (`KeyContext`) and the Keymap and says what to do (`KeyAction`). The shell
//! does it by calling the owning group's command. It names keys the way gpui
//! does (`"escape"`, `"enter"`, `"down"`, `"tab"`, a digit, a letter), which
//! is also what the nsh key translation produces.

use crate::go_to::RowKey;
use crate::keymap::{Command, Keymap, Shortcut, normalize_key};

/// A dialog Escape can close, topmost first in [`top_dialog`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DialogKind {
    /// The delete (or other) confirmation, above everything.
    Confirm,
    /// The sign-in dialog of a Server.
    SignIn,
    /// A host key to accept or reject.
    HostKey,
    /// A password or passphrase to ask for.
    Secret,
    /// The SSH config import, inside the Servers dialog.
    SshImport,
    /// The Server form, inside the Servers dialog.
    ServerForm,
    /// The Servers list.
    ServersList,
    /// The remote file picker.
    RemotePicker,
    /// The starting-time editor of the New Log Space dialog.
    StartEdit,
    /// The New Log Space dialog.
    NewSpace,
}

/// Which dialogs are open (a snapshot of the other groups' state).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DialogFlags {
    pub confirm: bool,
    pub sign_in: bool,
    /// At least one host key waits for an answer.
    pub host_prompt: bool,
    pub secret_prompt: bool,
    pub servers_dialog: bool,
    /// Inside the Servers dialog: the SSH import, or the Server form.
    pub ssh_import: bool,
    pub server_form: bool,
    pub remote_picker: bool,
    pub new_space: bool,
    /// Inside the New Log Space dialog: the starting-time editor.
    pub start_edit: bool,
}

/// The topmost open dialog, innermost first: the Confirm above everything,
/// the Servers dialog before the remote picker, the picker before the New
/// Log Space dialog, the Server form before the Servers list.
pub fn top_dialog(open: &DialogFlags) -> Option<DialogKind> {
    if open.confirm {
        Some(DialogKind::Confirm)
    } else if open.sign_in {
        Some(DialogKind::SignIn)
    } else if open.host_prompt {
        Some(DialogKind::HostKey)
    } else if open.secret_prompt {
        Some(DialogKind::Secret)
    } else if open.servers_dialog {
        // Drawn above the remote picker, whose Manage… opens it.
        Some(if open.ssh_import {
            DialogKind::SshImport
        } else if open.server_form {
            DialogKind::ServerForm
        } else {
            DialogKind::ServersList
        })
    } else if open.remote_picker {
        // Drawn above the New Log Space dialog it was opened from, which
        // stays open with what it had.
        Some(DialogKind::RemotePicker)
    } else if open.new_space && open.start_edit {
        Some(DialogKind::StartEdit)
    } else if open.new_space {
        Some(DialogKind::NewSpace)
    } else {
        None
    }
}

/// A key press: the key as gpui names it, and the modifiers held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyInput<'a> {
    pub key: &'a str,
    /// ⌘ or Ctrl.
    pub cmd: bool,
    pub shift: bool,
    pub alt: bool,
}

impl<'a> KeyInput<'a> {
    pub fn new(key: &'a str) -> Self {
        Self { key, cmd: false, shift: false, alt: false }
    }

    pub fn cmd(mut self) -> Self {
        self.cmd = true;
        self
    }

    pub fn shift(mut self) -> Self {
        self.shift = true;
        self
    }

    pub fn alt(mut self) -> Self {
        self.alt = true;
        self
    }

    /// The Shortcut this press makes.
    pub fn shortcut(&self) -> Shortcut {
        Shortcut { cmd: self.cmd, alt: self.alt, shift: self.shift, key: normalize_key(self.key) }
    }
}

/// What the router needs to know about the app.
#[derive(Debug, Clone, Copy, Default)]
pub struct KeyContext {
    pub dialogs: DialogFlags,
    /// The Go to bar is open.
    pub go_to_open: bool,
    /// The Project switcher modal is open, and whether it renames a Project.
    pub project_switcher: bool,
    pub project_renaming: bool,
    /// The Raw View is the open view.
    pub raw_view: bool,
    /// The Focus Pane, the Parsed View or the Raw View has a text selection.
    pub pane_selection: bool,
    pub text_selection: bool,
    /// A text field or menu has the keyboard (not the window itself).
    pub in_child: bool,
    /// The Search is open.
    pub search_open: bool,
}

/// The kind of Log Space ⌘1, ⌘2, ⌘3 pick in the New Log Space dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceKindKey {
    Static,
    Live,
    Scratch,
}

/// What a key press does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyAction {
    /// Nothing, and no one else gets it.
    Ignore,
    /// Cancel the topmost dialog.
    CloseDialog(DialogKind),
    CloseGoTo,
    /// ⌘1..⌘3 in the New Log Space dialog.
    SetSpaceKind(SpaceKindKey),
    AcceptConfirm,
    /// The Project switcher's keys.
    SwitcherClose,
    SwitcherNext,
    SwitcherPrev,
    SwitcherCommitRename,
    SwitcherSwitch,
    SwitcherRenameBackspace,
    SwitcherRenameChar(String),
    NextTab,
    PrevTab,
    /// ⌘1..⌘9: the tab with that number (9 is the last).
    SelectTab(usize),
    /// Escape in the Raw View: close the Search and the palette.
    RawEscape,
    CopyPaneSelection,
    CopyRawLine,
    CopyTextSelection,
    RunCommand(Command),
    MoveRow(RowKey),
    /// Escape with nothing else to close: clear the selection, close the
    /// Search, the panels and the palette.
    EscapeAll,
}

pub struct KeyRouter;

impl KeyRouter {
    /// What `input` does in `ctx`, given the user's `keymap`.
    pub fn on_key(input: KeyInput<'_>, ctx: &KeyContext, keymap: &Keymap) -> KeyAction {
        // gpui names the key "escape"; the arms below spell it "Escape".
        let key = match input.key {
            "escape" => "Escape",
            other => other,
        };
        let (cmd, shift, alt) = (input.cmd, input.shift, input.alt);

        // Escape closes the topmost dialog as its Cancel, and goes no further.
        if key == "Escape" {
            if let Some(dialog) = top_dialog(&ctx.dialogs) {
                return KeyAction::CloseDialog(dialog);
            }
        }
        // Then the Go to bar, handing the keyboard back to the view.
        if key == "Escape" && ctx.go_to_open {
            return KeyAction::CloseGoTo;
        }
        // The New Log Space dialog and the delete confirmation capture keys while open.
        if ctx.dialogs.new_space {
            // ⌘1, ⌘2, ⌘3 pick the kind of Log Space, and go no further.
            let start_edit_closed = !ctx.dialogs.start_edit && !ctx.dialogs.remote_picker;
            if cmd && !alt && !shift && start_edit_closed {
                let kind = match key {
                    "1" => Some(SpaceKindKey::Static),
                    "2" => Some(SpaceKindKey::Live),
                    "3" => Some(SpaceKindKey::Scratch),
                    _ => None,
                };
                if let Some(kind) = kind {
                    return KeyAction::SetSpaceKind(kind);
                }
            }
            return KeyAction::Ignore;
        }
        if ctx.dialogs.confirm {
            return if matches!(key, "Enter" | "enter") { KeyAction::AcceptConfirm } else { KeyAction::Ignore };
        }

        // Project switcher modal captures keys while open.
        if ctx.project_switcher {
            if cmd || alt {
                return KeyAction::Ignore;
            }
            return match key {
                "Escape" => KeyAction::SwitcherClose,
                "ArrowDown" => KeyAction::SwitcherNext,
                "ArrowUp" => KeyAction::SwitcherPrev,
                "Enter" | "enter" if ctx.project_renaming => KeyAction::SwitcherCommitRename,
                "Enter" | "enter" => KeyAction::SwitcherSwitch,
                "Backspace" if ctx.project_renaming => KeyAction::SwitcherRenameBackspace,
                "Backspace" => KeyAction::Ignore,
                other if ctx.project_renaming => KeyAction::SwitcherRenameChar(other.to_string()),
                _ => KeyAction::Ignore,
            };
        }

        // Working Set keyboard navigation.
        if cmd && !alt {
            if key.eq_ignore_ascii_case("tab") {
                return if shift { KeyAction::PrevTab } else { KeyAction::NextTab };
            }
            if !shift {
                if let Ok(digit) = key.parse::<usize>() {
                    if (1..=9).contains(&digit) {
                        return KeyAction::SelectTab(digit);
                    }
                }
            }
        }

        // Raw View: only Search and Markers apply, and plain keys belong to the editors.
        if ctx.raw_view && !cmd {
            return if key == "Escape" { KeyAction::RawEscape } else { KeyAction::Ignore };
        }

        if cmd && !shift && !alt && key == "c" {
            if ctx.pane_selection {
                return KeyAction::CopyPaneSelection;
            }
            if ctx.raw_view {
                return KeyAction::CopyRawLine;
            }
            if ctx.text_selection {
                return KeyAction::CopyTextSelection;
            }
        }

        // The Keymap. A Shortcut without ⌘ or ⌥ pressed in a text field or menu
        // belongs to it (the search field's own PressEnter subscription steps
        // through the Matches), and steps through Matches only while the
        // Search is open.
        let shortcut = input.shortcut();
        if let Some(command) = keymap.command_for(&shortcut) {
            let steps = matches!(command, Command::NextMatch | Command::PrevMatch);
            if !shortcut.is_plain() || (!ctx.in_child && (!steps || ctx.search_open)) {
                return KeyAction::RunCommand(command);
            }
            return KeyAction::Ignore;
        }

        // Moving between rows, while no text field has the keyboard.
        if !cmd && !shift && !alt {
            if let Some(row_key) = RowKey::from_key(key) {
                return if ctx.in_child { KeyAction::Ignore } else { KeyAction::MoveRow(row_key) };
            }
        }

        if !cmd && !shift && !alt && key == "Escape" {
            return KeyAction::EscapeAll;
        }
        KeyAction::Ignore
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(input: KeyInput<'_>, ctx: &KeyContext) -> KeyAction {
        KeyRouter::on_key(input, ctx, &Keymap::default())
    }

    #[test]
    fn escape_closes_the_innermost_dialog_first() {
        let mut d = DialogFlags { servers_dialog: true, server_form: true, ..Default::default() };
        assert_eq!(top_dialog(&d), Some(DialogKind::ServerForm), "the form closes before the Servers dialog");
        d.server_form = false;
        assert_eq!(top_dialog(&d), Some(DialogKind::ServersList));
        d.ssh_import = true;
        assert_eq!(top_dialog(&d), Some(DialogKind::SshImport));
        d.confirm = true;
        assert_eq!(top_dialog(&d), Some(DialogKind::Confirm), "the Confirm is on top of everything");
        assert_eq!(top_dialog(&DialogFlags::default()), None);
    }

    #[test]
    fn the_servers_dialog_opened_from_the_picker_closes_before_it() {
        let d = DialogFlags { servers_dialog: true, remote_picker: true, new_space: true, ..Default::default() };
        assert_eq!(top_dialog(&d), Some(DialogKind::ServersList));
        let d = DialogFlags { remote_picker: true, new_space: true, ..Default::default() };
        assert_eq!(top_dialog(&d), Some(DialogKind::RemotePicker), "the New Log Space dialog under it stays");
        let d = DialogFlags { new_space: true, ..Default::default() };
        assert_eq!(top_dialog(&d), Some(DialogKind::NewSpace));
        let d = DialogFlags { new_space: true, start_edit: true, ..Default::default() };
        assert_eq!(top_dialog(&d), Some(DialogKind::StartEdit));
    }

    #[test]
    fn host_key_secret_and_sign_in_dialogs_close_on_escape() {
        for (flags, kind) in [
            (DialogFlags { host_prompt: true, ..Default::default() }, DialogKind::HostKey),
            (DialogFlags { secret_prompt: true, ..Default::default() }, DialogKind::Secret),
            (DialogFlags { sign_in: true, ..Default::default() }, DialogKind::SignIn),
        ] {
            let ctx = KeyContext { dialogs: flags, ..Default::default() };
            assert_eq!(route(KeyInput::new("escape"), &ctx), KeyAction::CloseDialog(kind));
        }
    }

    #[test]
    fn escape_in_a_dialog_leaves_the_search_alone() {
        let ctx = KeyContext { dialogs: DialogFlags { servers_dialog: true, ..Default::default() }, search_open: true, ..Default::default() };
        assert_eq!(route(KeyInput::new("escape"), &ctx), KeyAction::CloseDialog(DialogKind::ServersList));
        let ctx = KeyContext { search_open: true, ..Default::default() };
        assert_eq!(route(KeyInput::new("escape"), &ctx), KeyAction::EscapeAll, "with no dialog, Escape closes the Search");
    }

    #[test]
    fn escape_closes_the_go_to_bar_after_dialogs() {
        let ctx = KeyContext { go_to_open: true, ..Default::default() };
        assert_eq!(route(KeyInput::new("escape"), &ctx), KeyAction::CloseGoTo);
        let ctx = KeyContext { go_to_open: true, dialogs: DialogFlags { confirm: true, ..Default::default() }, ..Default::default() };
        assert_eq!(route(KeyInput::new("escape"), &ctx), KeyAction::CloseDialog(DialogKind::Confirm));
    }

    #[test]
    fn the_new_log_space_dialog_picks_a_kind_with_cmd_digits_and_swallows_other_keys() {
        let ctx = KeyContext { dialogs: DialogFlags { new_space: true, ..Default::default() }, ..Default::default() };
        assert_eq!(route(KeyInput::new("2").cmd(), &ctx), KeyAction::SetSpaceKind(SpaceKindKey::Live));
        assert_eq!(route(KeyInput::new("3").cmd(), &ctx), KeyAction::SetSpaceKind(SpaceKindKey::Scratch));
        assert_eq!(route(KeyInput::new("4").cmd(), &ctx), KeyAction::Ignore);
        assert_eq!(route(KeyInput::new("a"), &ctx), KeyAction::Ignore);
        let picker = KeyContext { dialogs: DialogFlags { new_space: true, remote_picker: true, ..Default::default() }, ..Default::default() };
        assert_eq!(route(KeyInput::new("1").cmd(), &picker), KeyAction::Ignore, "not while the picker is above it");
    }

    #[test]
    fn enter_accepts_a_confirm_and_nothing_else_does() {
        let ctx = KeyContext { dialogs: DialogFlags { confirm: true, ..Default::default() }, ..Default::default() };
        assert_eq!(route(KeyInput::new("enter"), &ctx), KeyAction::AcceptConfirm);
        assert_eq!(route(KeyInput::new("a"), &ctx), KeyAction::Ignore);
    }

    #[test]
    fn ctrl_tab_cycles_and_cmd_digits_pick_a_tab() {
        let ctx = KeyContext::default();
        assert_eq!(route(KeyInput::new("tab").cmd(), &ctx), KeyAction::NextTab);
        assert_eq!(route(KeyInput::new("tab").cmd().shift(), &ctx), KeyAction::PrevTab);
        assert_eq!(route(KeyInput::new("9").cmd(), &ctx), KeyAction::SelectTab(9));
        assert_eq!(route(KeyInput::new("1").cmd(), &ctx), KeyAction::SelectTab(1));
        assert_eq!(route(KeyInput::new("0").cmd(), &ctx), KeyAction::RunCommand(Command::ResetZoom), "⌘0 is not a tab");
        assert_ne!(route(KeyInput::new("9").cmd().shift(), &ctx), KeyAction::SelectTab(9));
    }

    #[test]
    fn enter_steps_through_matches_only_with_the_search_open_and_no_field_focused() {
        let open = KeyContext { search_open: true, ..Default::default() };
        assert_eq!(route(KeyInput::new("enter"), &open), KeyAction::RunCommand(Command::NextMatch));
        assert_eq!(route(KeyInput::new("enter").shift(), &open), KeyAction::RunCommand(Command::PrevMatch));
        let closed = KeyContext::default();
        assert_eq!(route(KeyInput::new("enter"), &closed), KeyAction::Ignore, "no Search: Enter does nothing");
        assert_eq!(route(KeyInput::new("space"), &closed), KeyAction::Ignore);
    }

    #[test]
    fn enter_in_another_input_leaves_the_search_alone() {
        let ctx = KeyContext { search_open: true, in_child: true, ..Default::default() };
        assert_eq!(route(KeyInput::new("enter"), &ctx), KeyAction::Ignore, "the input keeps its own Enter");
        assert_eq!(route(KeyInput::new("g").cmd(), &ctx), KeyAction::RunCommand(Command::NextMatch), "a ⌘ shortcut still runs");
    }

    #[test]
    fn row_keys_move_the_selection_unless_a_field_has_the_keyboard() {
        let ctx = KeyContext::default();
        assert_eq!(route(KeyInput::new("down"), &ctx), KeyAction::MoveRow(RowKey::Down));
        assert_eq!(route(KeyInput::new("end"), &ctx), KeyAction::MoveRow(RowKey::End));
        assert_eq!(route(KeyInput::new("pageup"), &ctx), KeyAction::MoveRow(RowKey::PageUp));
        let typing = KeyContext { in_child: true, search_open: true, ..Default::default() };
        assert_eq!(route(KeyInput::new("end"), &typing), KeyAction::Ignore, "no row keys while typing in Search");
    }

    #[test]
    fn the_raw_view_keeps_plain_keys_for_its_editor() {
        let raw = KeyContext { raw_view: true, ..Default::default() };
        assert_eq!(route(KeyInput::new("down"), &raw), KeyAction::Ignore);
        assert_eq!(route(KeyInput::new("escape"), &raw), KeyAction::RawEscape);
        assert_eq!(route(KeyInput::new("c").cmd(), &raw), KeyAction::CopyRawLine);
        assert_eq!(route(KeyInput::new("f").cmd(), &raw), KeyAction::RunCommand(Command::ToggleSearch));
    }

    #[test]
    fn copy_goes_to_the_selection_there_is() {
        let pane = KeyContext { pane_selection: true, text_selection: true, ..Default::default() };
        assert_eq!(route(KeyInput::new("c").cmd(), &pane), KeyAction::CopyPaneSelection);
        let text = KeyContext { text_selection: true, ..Default::default() };
        assert_eq!(route(KeyInput::new("c").cmd(), &text), KeyAction::CopyTextSelection);
        assert_eq!(route(KeyInput::new("c").cmd(), &KeyContext::default()), KeyAction::Ignore);
    }

    #[test]
    fn the_project_switcher_captures_keys() {
        let ctx = KeyContext { project_switcher: true, ..Default::default() };
        assert_eq!(route(KeyInput::new("escape"), &ctx), KeyAction::SwitcherClose);
        assert_eq!(route(KeyInput::new("enter"), &ctx), KeyAction::SwitcherSwitch);
        assert_eq!(route(KeyInput::new("a"), &ctx), KeyAction::Ignore);
        assert_eq!(route(KeyInput::new("k").cmd(), &ctx), KeyAction::Ignore, "⌘ shortcuts wait while it is open");
        let renaming = KeyContext { project_switcher: true, project_renaming: true, ..Default::default() };
        assert_eq!(route(KeyInput::new("enter"), &renaming), KeyAction::SwitcherCommitRename);
        assert_eq!(route(KeyInput::new("a"), &renaming), KeyAction::SwitcherRenameChar("a".into()));
        // gpui spells Backspace lowercase, so it reaches the buffer as a key name (as before).
        assert_eq!(route(KeyInput::new("backspace"), &renaming), KeyAction::SwitcherRenameChar("backspace".into()));
        assert_eq!(route(KeyInput::new("Backspace"), &renaming), KeyAction::SwitcherRenameBackspace);
    }

    #[test]
    fn clear_file_and_risky_keys_have_no_default_shortcut() {
        let keymap = Keymap::default();
        assert!(keymap.shortcuts(Command::ClearFile).is_empty());
        assert_eq!(keymap.command_for(&Shortcut::parse("cmd-shift-k").unwrap()), None);
        assert_eq!(keymap.command_for(&Shortcut::parse("space").unwrap()), None);
        let ctx = KeyContext::default();
        assert_eq!(route(KeyInput::new("k").cmd().shift(), &ctx), KeyAction::Ignore);
        assert_eq!(route(KeyInput::new("space"), &ctx), KeyAction::Ignore);
    }
}
