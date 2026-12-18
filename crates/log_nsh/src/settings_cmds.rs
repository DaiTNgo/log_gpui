//! Commands on Settings (openspec agent-group-mcp, task 5.9): set a
//! setting by its key, give a command a Shortcut. Settings are the app's,
//! not a View's: they run whatever the View of their [`Ctx`].
//!
//! Run by an agent (`cx.actor`), a key of Settings › Agents (MCP Server,
//! Allow control, Allow devices, Port) is refused (`mcp::gate::
//! pref_change_allowed`): only the user grants an agent more. Both mean
//! nothing without `args`: not in the Command Palette (Settings and the
//! Keymap page are where the user does this).

use crate::cmd_args::{Arg, ArgKind};
use crate::cmd_ctx::Ctx;
use crate::palette_ui::Command;
use crate::prefs::{self, Kind};
use log_core::keymap::{self, Shortcut};
use serde_json::{Value, json};

const SET_ARGS: &[Arg] = &[
    Arg::required("key", ArgKind::Text, "The setting's key, as get_state with include settings lists them (syntaxColor, density, liveWindow…)."),
    Arg::optional("value", ArgKind::Scalar, "Its new value: true/false for a switch, a whole number for a number, one of the choices for a choice, a theme's name for theme."),
    Arg::optional("reset", ArgKind::Bool, "true: back to its default (no `value` then)."),
];

const SHORTCUT_ARGS: &[Arg] = &[
    Arg::required("command", ArgKind::Text, "The command: its id in list_commands (navigate.next_error) or its Keymap id."),
    Arg::required("shortcut", ArgKind::Text, "The Shortcut as keymap.json writes it: cmd-shift-f, alt-g, f5 (cmd is Ctrl on Windows and Linux)."),
];

pub fn commands() -> Vec<Command> {
    vec![
        Command { args: SET_ARGS, palette: false, ..Command::view("settings.set", "Settings", "Set a Setting", set) },
        Command { args: SHORTCUT_ARGS, palette: false, ..Command::view("settings.set_shortcut", "Settings", "Set a Shortcut", set_shortcut) },
    ]
}

/// The text a setting of kind `d` keeps for `v`, checked.
fn value_for(key: &str, kind: Kind, v: &Value) -> Result<String, String> {
    let text = match v {
        Value::String(s) => s.trim().to_string(),
        other => other.to_string(),
    };
    match kind {
        Kind::Switch(_) => match text.as_str() {
            "true" | "on" => Ok("true".into()),
            "false" | "off" => Ok("false".into()),
            _ => Err(format!("\"{key}\" is a switch: true or false")),
        },
        Kind::Number { .. } => {
            let n = prefs::parse_number(&text).ok_or_else(|| format!("\"{key}\" is a whole number"))?;
            match prefs::range(key) {
                Some(r) if !r.contains(&n) => Err(format!("\"{key}\" is from {} to {}", r.start(), r.end())),
                _ => Ok(n.to_string()),
            }
        }
        Kind::Choice { opts, .. } => opts
            .iter()
            .find(|(id, label)| id.eq_ignore_ascii_case(&text) || label.eq_ignore_ascii_case(&text))
            .map(|(id, _)| id.to_string())
            .ok_or_else(|| format!("\"{key}\" is one of {}", opts.iter().map(|(id, _)| *id).collect::<Vec<_>>().join(", "))),
        // Checked against the themes there are by "Theme: Select…".
        Kind::Theme => Ok(text),
        Kind::Text { .. } | Kind::Folder { .. } | Kind::Path { .. } | Kind::Command { .. } => Ok(text),
    }
}

/// Set a Setting: `key` takes `value` (or its default, `reset`), kept and
/// applied at once as Settings does. A key of Settings › Agents is refused
/// to an agent.
fn set(cx: &Ctx) -> Result<Value, String> {
    let w = cx.w;
    let key = cx.text("key").map(str::trim).ok_or("missing `key`")?;
    let d = prefs::def_of(key).ok_or_else(|| format!("there is no setting \"{key}\""))?;
    if cx.actor.is_some() {
        crate::mcp::gate::pref_change_allowed(key)?;
    }
    let key = d.key;
    if cx.flag("reset") == Some(true) {
        if cx.arg("value").is_some() {
            return Err("give `value` or `reset`, not both".into());
        }
        crate::settings::reset(w, key);
    } else {
        let v = cx.arg("value").ok_or("missing `value` (or `reset`: true)")?;
        let text = value_for(key, d.kind, v)?;
        if d.kind == Kind::Theme {
            // The theme's own run: it knows the themes there are.
            return crate::theme_ui::select(&cx.with_args(json!({ "name": text })));
        }
        if key == prefs::MCP_DEVICES && text == "true" && !w.set.prefs.with_untracked(|p| p.switch(prefs::MCP_CONTROL)) {
            return Err("\"Allow devices\" turns on only while \"Allow control\" is on".into());
        }
        crate::settings::set_value(w, key, text);
    }
    Ok(json!({ "key": key, "value": value_now(w, key) }))
}

/// Setting `key` now, as JSON (a switch: true/false, a number, a choice's
/// id or a theme's name); `Null` for no such setting.
pub(crate) fn value_now(w: crate::state::Ws, key: &str) -> Value {
    let Some(d) = prefs::def_of(key) else { return Value::Null };
    w.set.prefs.with_untracked(|p| match d.kind {
        Kind::Switch(_) => json!(p.switch(key)),
        Kind::Number { .. } => json!(p.number(key)),
        Kind::Choice { .. } | Kind::Theme | Kind::Text { .. } | Kind::Folder { .. } | Kind::Path { .. } | Kind::Command { .. } => json!(p.choice(key)),
    })
}

/// The Keymap's command `name` names: a Command of the Command Palette by
/// its id (one with a Keymap command), or the Keymap's own id.
fn keymap_command(cx: &Ctx, name: &str) -> Option<keymap::Command> {
    let by_palette = cx.w.palette.commands.with_untracked(|v| v.iter().find(|c| *c.id == *name).and_then(|c| c.keymap));
    by_palette.or_else(|| keymap::Command::ALL.iter().copied().find(|k| k.id() == name))
}

/// Set a Shortcut: `command` gets `shortcut` (one that had it loses it), as
/// a key pressed on the Keymap page gives it.
fn set_shortcut(cx: &Ctx) -> Result<Value, String> {
    let name = cx.text("command").map(str::trim).ok_or("missing `command`")?;
    let typed = cx.text("shortcut").map(str::trim).ok_or("missing `shortcut`")?;
    let cmd = keymap_command(cx, name).ok_or_else(|| format!("\"{name}\" has no Shortcut to set: only the commands of the Keymap page do"))?;
    let sc = Shortcut::parse(typed).ok_or_else(|| format!("\"{typed}\" is not a Shortcut: write it as cmd-shift-f"))?;
    let note = crate::settings::set_shortcut(cx.w, cmd, sc)?;
    Ok(cx.note(note))
}
