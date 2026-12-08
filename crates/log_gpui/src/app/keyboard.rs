//! Logic: keyboard shortcut handling. What a key means in the state the app
//! is in is `log_core::ui_model::settings::keyboard` (`KeyRouter`); this file
//! reads the GPUI event into it and calls the command it names.

use super::AppView;
use gpui::{
    Context, KeyDownEvent,
    Window,
};
use log_core::ui_model::settings::keyboard::{
    DialogKind, KeyAction, KeyContext, KeyInput, KeyRouter, SpaceKindKey, top_dialog,
};

impl AppView {
    /// Tell the model which dialogs that hold GPUI inputs are open, for its Escape stack.
    pub fn sync_shell_dialogs(&mut self) {
        self.model.sources.shell_dialogs = self.remote_gui.shell_dialogs();
    }

    /// Close the topmost open dialog as its Cancel would, innermost first
    /// (the Confirm above everything, the Servers dialog before the remote
    /// picker, the picker before the New Log Space dialog, the Server form
    /// before the Servers list). Returns whether one was open.
    pub fn close_top_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        self.sync_shell_dialogs();
        match top_dialog(&self.model.dialog_flags()) {
            Some(dialog) => {
                self.close_dialog(dialog, cx);
                true
            }
            None => false,
        }
    }

    /// The Cancel of `dialog`.
    pub(crate) fn close_dialog(&mut self, dialog: DialogKind, cx: &mut Context<Self>) {
        match dialog {
            DialogKind::Confirm => self.cancel_confirm(cx),
            DialogKind::SignIn => self.answer_sign_in(None, cx),
            DialogKind::HostKey => self.answer_host_key(false, cx),
            DialogKind::Secret => self.cancel_secret_prompt(cx),
            DialogKind::SshImport => self.close_ssh_import(cx),
            DialogKind::ServerForm => self.cancel_server_form(cx),
            DialogKind::ServersList => self.close_servers_dialog(cx),
            DialogKind::RemotePicker => self.close_remote_picker(cx),
            DialogKind::StartEdit => self.new_space_cancel_start(cx),
            DialogKind::NewSpace => self.new_space_cancel(cx),
        }
    }

    pub(crate) fn handle_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        let input = KeyInput {
            key: event.keystroke.key.as_str(),
            cmd: modifiers.platform || modifiers.control,
            shift: modifiers.shift,
            alt: modifiers.alt,
        };
        self.sync_shell_dialogs();
        let ctx = KeyContext {
            dialogs: self.model.dialog_flags(),
            go_to_open: self.model.query.go_to.is_some(),
            project_switcher: self.model.workspace.project_switcher_open,
            project_renaming: self.model.workspace.project_renaming.is_some(),
            raw_view: self.model.view.view_mode == crate::workspace::working_set::ViewMode::Raw,
            pane_selection: self.model.focus.pane_selection.is_some(),
            text_selection: self.model.view.text_selection.is_some(),
            in_child: window.focused(cx).is_some_and(|handle| handle != self.focus_handle),
            search_open: self.model.focus.focus.search().is_open,
        };
        match KeyRouter::on_key(input, &ctx, &self.model.settings.keymap) {
            KeyAction::Ignore => {}
            KeyAction::CloseDialog(dialog) => self.close_dialog(dialog, cx),
            KeyAction::CloseGoTo => self.close_go_to(window, cx),
            KeyAction::SetSpaceKind(kind) => {
                use crate::workspace::new_space::NewSpaceKind;
                let kind = match kind {
                    SpaceKindKey::Static => NewSpaceKind::Static,
                    SpaceKindKey::Live => NewSpaceKind::Live,
                    SpaceKindKey::Scratch => NewSpaceKind::Scratch,
                };
                self.new_space_set_kind(kind, cx);
            }
            KeyAction::AcceptConfirm => self.accept_confirm(cx),
            KeyAction::SwitcherClose => {
                self.model.workspace.project_switcher_open = false;
                self.model.workspace.project_renaming = None;
                self.model.workspace.project_rename_buffer.clear();
                cx.notify();
            }
            KeyAction::SwitcherNext => {
                let count = self.model.workspace.workspace_state.project_count();
                if count > 0 {
                    self.model.workspace.project_switcher_index = (self.model.workspace.project_switcher_index + 1) % count;
                }
                cx.notify();
            }
            KeyAction::SwitcherPrev => {
                let count = self.model.workspace.workspace_state.project_count();
                if count > 0 {
                    self.model.workspace.project_switcher_index = (self.model.workspace.project_switcher_index + count - 1) % count;
                }
                cx.notify();
            }
            KeyAction::SwitcherCommitRename => self.commit_project_rename(cx),
            KeyAction::SwitcherSwitch => {
                if let Some(proj) = self.model.workspace.workspace_state.projects.get(self.model.workspace.project_switcher_index) {
                    let id = proj.id.clone();
                    self.switch_project_to(&id, cx);
                }
            }
            KeyAction::SwitcherRenameBackspace => {
                self.model.workspace.project_rename_buffer.pop();
                cx.notify();
            }
            KeyAction::SwitcherRenameChar(key) => self.project_rename_push_char(&key, cx),
            KeyAction::PrevTab => self.prev_tab(cx),
            KeyAction::NextTab => self.next_tab(cx),
            KeyAction::SelectTab(digit) => self.select_tab_number(digit, cx),
            KeyAction::RawEscape => {
                self.model.focus.focus.search_mut().is_open = false;
                self.model.settings.is_palette_open = false;
                cx.notify();
            }
            KeyAction::CopyPaneSelection => self.copy_pane_selection(cx),
            KeyAction::CopyRawLine => self.copy_selected_raw_line(cx),
            KeyAction::CopyTextSelection => self.copy_text_selection(cx),
            KeyAction::RunCommand(command) => self.execute_command(command, window, cx),
            KeyAction::MoveRow(row_key) => self.move_row_by_key(row_key, cx),
            KeyAction::EscapeAll => {
                self.clear_text_selection(cx);
                self.model.focus.focus.search_mut().is_open = false;
                self.close_all_panels();
                self.model.settings.is_palette_open = false;
                cx.notify();
            }
        }
    }

    /// Select the row `key` lands on and scroll to it. End turns Follow back
    /// on in a live Log Space.
    pub(crate) fn move_row_by_key(&mut self, key: crate::go_to::RowKey, cx: &mut Context<Self>) {
        let (top, in_sight) = self.rows_in_sight();
        let len = self.model.workspace.view.len();
        if let Some(row) = crate::go_to::row_for_key(key, self.model.view.selected_row_pos, top, in_sight, len) {
            self.jump_to_row(row, cx);
        }
        if key == crate::go_to::RowKey::End && self.active_space_is_live() {
            self.set_follow(true, cx);
        }
    }

    /// The first row in sight in the Parsed View and how many rows fit.
    fn rows_in_sight(&self) -> (usize, usize) {
        let row_height = self.text_scale().row_height();
        let height = f32::from(self.canvas_bounds.get().size.height);
        let in_sight = if height > 0.0 { (height / row_height).floor() as usize } else { 20 };
        let top = self.scroll_handle.0.borrow().base_handle.logical_scroll_top().0;
        (top, in_sight.max(1))
    }
}
