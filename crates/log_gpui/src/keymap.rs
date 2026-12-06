//! `log_core::keymap`, plus the gpui side of a `Shortcut`: reading a key press
//! and drawing it.

use gpui::{Keystroke, Modifiers};
pub use log_core::keymap::*;

pub trait ShortcutExt {
    /// The Shortcut a key press makes.
    fn from_keystroke(keystroke: &Keystroke) -> Shortcut;
    /// The gpui keystroke to draw it with: ⌘ on macOS, Ctrl elsewhere.
    fn keystroke(&self) -> Keystroke;
}

impl ShortcutExt for Shortcut {
    fn from_keystroke(keystroke: &Keystroke) -> Shortcut {
        let m = keystroke.modifiers;
        Shortcut {
            cmd: m.platform || m.control,
            alt: m.alt,
            shift: m.shift,
            key: normalize_key(&keystroke.key),
        }
    }

    fn keystroke(&self) -> Keystroke {
        let mut modifiers = Modifiers::default();
        if self.cmd {
            if cfg!(target_os = "macos") {
                modifiers.platform = true;
            } else {
                modifiers.control = true;
            }
        }
        modifiers.alt = self.alt;
        modifiers.shift = self.shift;
        Keystroke { modifiers, key: self.key.clone(), key_char: None }
    }
}
