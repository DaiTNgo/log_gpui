//! The Command Palette's list.

use crate::keymap::Command;

pub struct PaletteCommand {
    pub name: &'static str,
    pub action: Command,
}

/// Every Command but the palette itself, in the Keymap's order.
pub fn list() -> Vec<PaletteCommand> {
    Command::ALL
        .into_iter()
        .filter(|&c| c != Command::CommandPalette)
        .map(|c| PaletteCommand { name: c.name(), action: c })
        .collect()
}

/// What opening the palette does to its state: the palette command toggles
/// it, any other command closes it.
pub fn is_open_after(command: Command, was_open: bool) -> bool {
    command == Command::CommandPalette && !was_open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_has_every_command_but_the_palette() {
        let list = list();
        assert_eq!(list.len(), Command::ALL.len() - 1);
        assert!(list.iter().all(|c| c.action != Command::CommandPalette));
        assert_eq!(list[0].name, Command::ALL[0].name());
    }

    #[test]
    fn the_palette_toggles_and_other_commands_close_it() {
        assert!(is_open_after(Command::CommandPalette, false));
        assert!(!is_open_after(Command::CommandPalette, true));
        assert!(!is_open_after(Command::ToggleSearch, true));
    }
}
