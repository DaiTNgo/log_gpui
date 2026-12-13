//! Commands of the Command Palette (⌘K) that other parts of the window
//! bring: Quick Connect, the Devices' Add and Import, Search's Regex switch,
//! Markers, Text Highlights, Bookmarks, the Log Format of the file shown, and
//! the Inspector's Pretty switch.
//! They join the registry at start ([`install`]), so their shortcuts are
//! bound by it like the built-in ones.

use crate::palette_ui::Command;
use crate::state::*;

/// Quick Connect (⌘⇧O): the Open picker, its field ready for
/// `user@host:/path`; the server is listed there, without leaving it.
pub fn quick_connect(w: Ws) {
    w.open_picker();
    w.pk.opt.quick.set(true);
}

pub fn commands() -> Vec<Command> {
    let c = |id: &'static str, group: &'static str, title: &'static str, key: &'static str, log_only, on: Option<fn(Ws) -> bool>, run: fn(Ws)| Command { key: key.into(), log_only, on, ..Command::new(id, group, title, run) };
    let mut v = vec![
        c("workspace.quick_connect", "Workspace", "Quick Connect…", "mod+shift+o", false, None, quick_connect),
        c("devices.add", "Devices", "Add Device…", "", false, None, crate::devices::add_device),
        c("devices.import_ssh", "Devices", "Import from ~/.ssh/config…", "", false, None, crate::devices::import_ssh_config),
        c("search.regex", "Search", "Regex", "mod+alt+r", true, Some(|w| w.regex.get()), |w| w.regex.set(!w.regex.get_untracked())),
        c("marker.add", "Marker", "Add", "m", true, None, |w| w.mark_here(None)),
        c("highlight.add_everywhere", "Highlight", "Add Everywhere", "h", true, None, |w| w.mark_everywhere(None)),
        c("highlight.color", "Highlight", "Color…", "mod+shift+h", true, None, |w| w.color_menu()),
        c("bookmark.add_lines", "Bookmark", "Add Lines", "b", true, None, |w| w.bookmark_lines(None)),
        c("bookmark.add_to_last", "Bookmark", "Add to Last Used", "shift+b", true, None, |w| w.add_to_last()),
        crate::diagnostics::command(),
        c("log_format.edit_this", "Log Format", "Edit for This File…", "", true, None, crate::log_format_ui::open_space_format),
        // No Shortcut of its own: the Keymap can give it one.
        Command { keymap: Some(log_core::keymap::Command::ToggleInspectorPretty), ..c("inspector.toggle_pretty", "Inspector", "Toggle Pretty", "", false, Some(crate::inspector::pretty_on), crate::inspector::toggle_pretty) },
    ];
    v.extend(crate::perf_monitor::commands());
    v
}

/// Called once by the root component.
pub fn install(w: Ws) {
    for c in commands() {
        w.palette.add(c);
    }
}
