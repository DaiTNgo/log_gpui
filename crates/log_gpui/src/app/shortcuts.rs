//! Logic: changing the Keymap from its Settings page, and saving it.

use crate::keymap::ShortcutExt as _;
use super::AppView;
use crate::keymap::{Command, Shortcut};
use gpui::{Context, Keystroke, Window};

pub use log_core::ui_model::settings::keymap::{Recorded, shortcut_label};

impl AppView {
    /// Wait for the next key press in the Keymap settings, for `command`.
    pub fn start_recording_shortcut(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.model.settings.keymap_recording = Some(command);
        self.model.settings.keymap_message = None;
        window.focus(&self.keymap_record_focus, cx);
        cx.notify();
    }

    pub fn cancel_recording_shortcut(&mut self, cx: &mut Context<Self>) {
        self.model.settings.keymap_recording = None;
        cx.notify();
    }

    /// A key pressed while recording: Escape alone cancels, anything else is
    /// added to the Command being recorded for.
    pub fn record_shortcut(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) {
        let Some(command) = self.model.settings.keymap_recording else { return };
        let shortcut = Shortcut::from_keystroke(keystroke);
        match log_core::ui_model::settings::keymap::record(&mut self.model.settings.keymap, command, shortcut) {
            Recorded::Waiting => return,
            Recorded::Cancelled => {
                self.cancel_recording_shortcut(cx);
                return;
            }
            Recorded::Assigned { message } => self.model.settings.keymap_message = message,
        }
        self.model.settings.keymap_recording = None;
        self.save_keymap(cx);
    }

    pub fn remove_shortcut(&mut self, command: Command, shortcut: &Shortcut, cx: &mut Context<Self>) {
        self.model.settings.keymap.remove(command, shortcut);
        self.model.settings.keymap_message = None;
        self.save_keymap(cx);
    }

    pub fn reset_shortcuts(&mut self, command: Command, cx: &mut Context<Self>) {
        self.model.settings.keymap.reset(command);
        self.model.settings.keymap_message = None;
        self.save_keymap(cx);
    }

    pub fn reset_all_shortcuts(&mut self, cx: &mut Context<Self>) {
        self.model.settings.keymap.reset_all();
        self.model.settings.keymap_message = None;
        self.save_keymap(cx);
    }

    fn save_keymap(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = self.model.settings.keymap.save_to(&self.model.settings.keymap_path) {
            self.model.workspace.notice = Some(format!("Shortcuts could not be saved: {e}"));
        }
        cx.notify();
    }
}
