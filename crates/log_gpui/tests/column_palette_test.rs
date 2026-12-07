use log_gpui::column::{ColumnLayoutState, PinnableColumn};

#[test]
fn test_command_palette_unpin_all_action() {
    use log_gpui::keymap::Command;
    use log_gpui::ui::command_palette::CommandPalette;

    // 1. Verify Command Palette lists "Columns: Unpin All"
    let commands = CommandPalette::list();
    let unpin_cmd = commands
        .iter()
        .find(|cmd| cmd.name == "Columns: Unpin All")
        .expect("Command Palette must display 'Columns: Unpin All'");

    assert!(matches!(unpin_cmd.action, Command::UnpinAllColumns));

    // 2. Verify triggering unpin_all releases all pinned columns
    let mut state = ColumnLayoutState::new();
    state.pin(PinnableColumn::Timestamp);
    state.pin(PinnableColumn::Module);
    assert_eq!(state.pinned_columns().len(), 2);

    state.unpin_all();
    assert!(state.pinned_columns().is_empty());
    assert_eq!(state.unpinned_columns().len(), 3);
}

