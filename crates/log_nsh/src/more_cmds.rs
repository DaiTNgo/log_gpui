//! Commands of the Command Palette (⌘K) that other parts of the window
//! bring: Quick Connect, the Devices' Add and Import, Search's Regex switch,
//! Markers, Text Highlights, Bookmarks, the Log Format of the file shown, and
//! the Inspector's Pretty switch.
//! Those on a View (Regex, Bookmarks) run on an Agent Tab in the
//! background too; Markers and Text Highlights act on the text selected in
//! the window, so only where it shows.
//! They join the registry at start ([`install`]), so their shortcuts are
//! bound by it like the built-in ones.

use crate::cmd_args::{Arg, ArgKind};
use crate::cmd_ctx::{Ctx, NO_LOG};
use crate::marks::SWATCH_NAMES;
use crate::palette_ui::{Command, Scope};
use crate::state::*;
use serde_json::{Value, json};

/// Quick Connect (⌘⇧O): the Open picker, its field ready for
/// `user@host:/path`; the server is listed there, without leaving it.
pub fn quick_connect(w: Ws) {
    w.open_picker();
    w.pk.opt.quick.set(true);
}

pub fn commands() -> Vec<Command> {
    let c = |id: &'static str, group: &'static str, title: &'static str, key: &'static str, log_only, on: Option<fn(Ws) -> bool>, run: fn(Ws)| Command { key: key.into(), log_only, on, ..Command::new(id, group, title, run) };
    // On the View of the run, shown or not.
    let v = |id: &'static str, group: &'static str, title: &'static str, key: &'static str, run: fn(&Ctx) -> Result<Value, String>| Command { key: key.into(), log_only: true, ..Command::view(id, group, title, run) };
    // On the text selected in a line of the window.
    let win = |id: &'static str, group: &'static str, title: &'static str, key: &'static str, run: fn(Ws)| Command { key: key.into(), log_only: true, ..Command::window(id, group, title, run) };
    let mut out = vec![
        Command { asks: true, ..c("workspace.quick_connect", "Workspace", "Quick Connect…", "mod+shift+o", false, None, quick_connect) },
        Command { asks: true, ..c("devices.add", "Devices", "Add Device…", "", false, None, crate::devices::add_device) },
        Command { asks: true, ..c("devices.import_ssh", "Devices", "Import from ~/.ssh/config…", "", false, None, crate::devices::import_ssh_config) },
        Command { on: Some(|w| w.regex.get()), ..v("search.regex", "Search", "Regex", "mod+alt+r", toggle_regex) },
        win("marker.add", "Marker", "Add", "m", |w| w.mark_here(None)),
        win("highlight.add_everywhere", "Highlight", "Add Everywhere", "h", |w| w.mark_everywhere(None)),
        Command { asks: true, args: COLOR_ARGS, scope: Scope::Window, ..v("highlight.color", "Highlight", "Color…", "mod+shift+h", highlight_color) },
        v("bookmark.add_lines", "Bookmark", "Add Lines", "b", |cx| bookmark(cx, false)),
        v("bookmark.add_to_last", "Bookmark", "Add to Last Used", "shift+b", |cx| bookmark(cx, true)),
        Command { asks: true, ..crate::diagnostics::command() },
        Command { asks: true, ..c("log_format.edit_this", "Log Format", "Edit for This File…", "", true, None, crate::log_format_ui::open_space_format) },
        // No Shortcut of its own: the Keymap can give it one. A setting: whatever the View.
        Command { keymap: Some(log_core::keymap::Command::ToggleInspectorPretty), on: Some(crate::inspector::pretty_on), ..Command::shared("inspector.toggle_pretty", "Inspector", "Toggle Pretty", crate::inspector::toggle_pretty) },
    ];
    out.extend(crate::perf_monitor::commands());
    out
}

/// Search's Regex switch of the View of `cx`: on or off.
fn toggle_regex(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let on = !v.regex.get_untracked();
    v.regex.set(on);
    Ok(json!({ "on": on }))
}

/// What Color… takes instead of its menu.
const COLOR_ARGS: &[Arg] = &[
    Arg::required("color", ArgKind::OneOf(&SWATCH_NAMES), "The color of the Marker or Text Highlight."),
    Arg::optional("everywhere", ArgKind::Bool, "true: the selected text in every line (a Text Highlight); false or left out: a Marker on it in this line."),
];

/// Color… (⌘⇧H): the text selected in a line in `color`, as a Marker
/// there or, `everywhere`, a Text Highlight. Without a color, the menu of
/// the six (each item calls this again with its own). The selection is
/// the window's: only on the View shown.
pub fn highlight_color(cx: &Ctx) -> Result<Value, String> {
    let w = cx.window()?;
    let Some(name) = cx.text("color") else {
        w.color_menu();
        return Ok(Value::Null);
    };
    let i = SWATCH_NAMES.iter().position(|n| *n == name).ok_or_else(|| format!("there is no color {name}"))?;
    if w.marks.text_sel.get_untracked().is_none() {
        return Err("no text is selected in a line".into());
    }
    if cx.flag("everywhere").unwrap_or(false) { w.mark_everywhere(Some(i)) } else { w.mark_here(Some(i)) }
    Ok(Value::Null)
}

/// B (⇧B: `to_last`, the Bookmark used last): on screen, the lines
/// selected in the gutter or the selected line (`Ws::bookmark_lines`); on a
/// View in the background, its selected line, the Bookmark by `cx.actor`.
fn bookmark(cx: &Ctx, to_last: bool) -> Result<Value, String> {
    if cx.on_screen() {
        if to_last { cx.w.add_to_last() } else { cx.w.bookmark_lines(None) }
        return Ok(Value::Null);
    }
    let v = cx.tab_view()?;
    let space = v.file.with_untracked(|f| f.as_ref().map(|f| f.key())).ok_or(NO_LOG)?;
    let row = v.selected.get_untracked().ok_or("no line is selected in this tab")?;
    cx.w.bookmark_rows_in(space, &[row], to_last, cx.actor.as_deref());
    Ok(json!({ "row": row }))
}

/// Called once by the root component.
pub fn install(w: Ws) {
    for c in commands() {
        w.palette.add(c);
    }
}
