//! Changing the Keymap from its Settings page. The file the Keymap is read
//! from and saved to is the one `crate::keymap` already defines
//! (`Keymap::load` / `save_to`); nothing about its format changes here.

use crate::keymap::{AssignError, Command, Keymap, Shortcut};

/// How a Shortcut reads in a message: `⌘⇧F` on macOS, `Ctrl+Shift+F` elsewhere.
pub fn shortcut_label(shortcut: &Shortcut) -> String {
    shortcut_label_for(shortcut, cfg!(target_os = "macos"))
}

/// `shortcut_label` for either platform.
pub fn shortcut_label_for(shortcut: &Shortcut, mac: bool) -> String {
    let mut out = String::new();
    if shortcut.cmd {
        out.push_str(if mac { "⌘" } else { "Ctrl+" });
    }
    if shortcut.alt {
        out.push_str(if mac { "⌥" } else { "Alt+" });
    }
    if shortcut.shift {
        out.push_str(if mac { "⇧" } else { "Shift+" });
    }
    let key = match shortcut.key.as_str() {
        "up" => "↑".to_string(),
        "down" => "↓".to_string(),
        "left" => "←".to_string(),
        "right" => "→".to_string(),
        "enter" => "Enter".to_string(),
        "space" => "Space".to_string(),
        "escape" => "Esc".to_string(),
        "tab" => "Tab".to_string(),
        "backspace" => "Backspace".to_string(),
        key => key.to_uppercase(),
    };
    out.push_str(&key);
    out
}

/// What a key pressed while the Keymap page records did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    /// A modifier on its own: keep waiting.
    Waiting,
    /// Escape alone: recording stopped, nothing changed.
    Cancelled,
    /// The Command got the Shortcut (or it was refused): recording stopped,
    /// the Keymap is to be saved, `message` says what else happened.
    Assigned { message: Option<String> },
}

/// A key pressed while recording for `command`: Escape alone cancels,
/// anything else is added to the Command being recorded for.
pub fn record(keymap: &mut Keymap, command: Command, shortcut: Shortcut) -> Recorded {
    if shortcut.is_modifier_only() {
        return Recorded::Waiting;
    }
    if shortcut.key == "escape" && !shortcut.cmd && !shortcut.alt && !shortcut.shift {
        return Recorded::Cancelled;
    }
    let label = shortcut_label(&shortcut);
    let message = match keymap.add(command, shortcut) {
        Ok(Some(previous)) => Some(format!("{label} now runs “{}”; “{}” no longer has it.", command.name(), previous.name())),
        Ok(None) => None,
        Err(AssignError::Fixed) => Some(format!("{label} cannot be changed; choose another shortcut.")),
        Err(AssignError::ModifierOnly) => None,
    };
    Recorded::Assigned { message }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sc(text: &str) -> Shortcut {
        Shortcut::parse(text).unwrap()
    }

    #[test]
    fn labels_follow_the_platform() {
        assert_eq!(shortcut_label_for(&sc("cmd-shift-l"), true), "⌘⇧L");
        assert_eq!(shortcut_label_for(&sc("cmd-shift-l"), false), "Ctrl+Shift+L");
        assert_eq!(shortcut_label_for(&sc("cmd-alt-down"), true), "⌘⌥↓");
        assert_eq!(shortcut_label_for(&sc("shift-enter"), false), "Shift+Enter");
    }

    #[test]
    fn a_recorded_shortcut_runs_its_command() {
        let mut keymap = Keymap::default();
        assert_eq!(record(&mut keymap, Command::ToggleSearch, sc("cmd-shift-l")), Recorded::Assigned { message: None });
        assert_eq!(keymap.command_for(&sc("cmd-shift-l")), Some(Command::ToggleSearch));
    }

    #[test]
    fn taking_a_shortcut_says_which_command_lost_it() {
        let mut keymap = Keymap::default();
        let Recorded::Assigned { message } = record(&mut keymap, Command::ToggleFollow, sc("cmd-f")) else { panic!() };
        let message = message.unwrap_or_default();
        assert!(message.contains("Search: Find in Log"), "{message}");
        assert!(keymap.shortcuts(Command::ToggleSearch).is_empty());
    }

    #[test]
    fn escape_cancels_and_fixed_keys_are_refused() {
        let mut keymap = Keymap::default();
        assert_eq!(record(&mut keymap, Command::ToggleFollow, sc("escape")), Recorded::Cancelled);
        assert!(keymap.is_default(Command::ToggleFollow));
        let Recorded::Assigned { message } = record(&mut keymap, Command::ToggleFollow, sc("cmd-c")) else { panic!() };
        assert!(message.unwrap_or_default().contains("cannot be changed"));
        assert!(keymap.is_default(Command::ToggleFollow));
    }

    #[test]
    fn a_modifier_alone_keeps_waiting() {
        let mut keymap = Keymap::default();
        let modifier = Shortcut { cmd: true, alt: false, shift: false, key: "shift".into() };
        assert_eq!(record(&mut keymap, Command::ToggleFollow, modifier), Recorded::Waiting);
    }

    #[test]
    fn removing_and_resetting_work_on_the_saved_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keymap.json");
        let mut keymap = Keymap::default();
        keymap.remove(Command::ToggleSearch, &sc("cmd-f"));
        keymap.save_to(&path).unwrap();
        let back = Keymap::load(&path).unwrap();
        assert_eq!(back.command_for(&sc("cmd-f")), None, "a removed shortcut stays removed");
        let mut keymap = back;
        keymap.reset(Command::ToggleSearch);
        keymap.save_to(&path).unwrap();
        assert_eq!(Keymap::load(&path).unwrap().command_for(&sc("cmd-f")), Some(Command::ToggleSearch));
    }

    #[test]
    fn a_recorded_shortcut_is_saved_in_the_keymap_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keymap.json");
        let mut keymap = Keymap::default();
        record(&mut keymap, Command::ToggleSearch, sc("cmd-shift-l"));
        keymap.save_to(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("cmd-shift-l"), "{saved}");
    }
}
