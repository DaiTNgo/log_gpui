//! Commands on Log Spaces (openspec agent-group-mcp, tasks 4.5 and 5.8):
//! Open Files… with the paths to open, and the Log Space group: Rename,
//! Add Files, Remove File, Log Format, Read Files Again. Each one runs on
//! the Log Space of the View of its [`Ctx`] (an Agent Tab's in the
//! background too: a Log Space is one for every tab on it), or on the one
//! its `space` argument names.
//!
//! The dialogs ask for what an agent gives as `args`: Open Files' picker
//! and Rename's card, once confirmed, call the same function with the
//! `args` filled in (one path). The Commands that mean nothing without
//! `args` are left out of the Command Palette (`palette: false`).

use crate::actions::{Target, folder_files};
use crate::cmd_args::{Arg, ArgKind};
use crate::cmd_ctx::{Ctx, NO_LOG};
use crate::palette_ui::Command;
use crate::saved::{SpaceEntry, SpaceKind};
use log_core::log_format::FormatChoice;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::rc::Rc;

/// What Open Files… takes instead of the Open picker.
pub const OPEN_ARGS: &[Arg] = &[
    Arg::required("paths", ArgKind::Paths, "Files or folders on this computer (absolute, or ~/); a folder opens every file in it."),
    Arg::optional("kind", ArgKind::OneOf(&["static", "live"]), "static (default): the files as they are; live: followed as they grow (files only)."),
    Arg::optional("name", ArgKind::Text, "The new Log Space's name (left out: named after the files)."),
    Arg::optional("names", ArgKind::Texts, "Each file's name in the Log Space, in the order of `paths`."),
    Arg::optional("into", ArgKind::Int, "The id of a Log Space to add them to (a Static one for static, a Live one for live) instead of a new one."),
];

/// The `space` argument of the Log Space Commands.
const SPACE: Arg = Arg::optional("space", ArgKind::Int, "The Log Space's id (left out: the one the target's tab shows).");

const RENAME_ARGS: &[Arg] = &[
    Arg::required("name", ArgKind::Text, "The new name."),
    Arg::optional("file", ArgKind::Int, "Rename this file of the Log Space (its place, from 0) instead of the Log Space; the file on disk keeps its name."),
    SPACE,
];

const ADD_ARGS: &[Arg] = &[
    Arg::required("paths", ArgKind::Paths, "Files or folders on this computer to add (a folder: every file in it)."),
    Arg::optional("names", ArgKind::Texts, "Each file's name in the Log Space, in the order of `paths`."),
    SPACE,
];

const REMOVE_ARGS: &[Arg] = &[Arg::required("file", ArgKind::Int, "The file to take out (its place in the Log Space, from 0); the file on disk is unchanged."), SPACE];

const FORMAT_ARGS: &[Arg] = &[
    Arg::required("format", ArgKind::Text, "A Log Format's name or id (get_state with include log_formats lists them), or \"Auto-detect\"."),
    Arg::optional("file", ArgKind::Int, "Set this file's Log Format (its place, from 0) instead of the Log Space's: in a Log Space of several files the Source File's Log Format it reads with when shown alone, in one of a single file the file's own."),
    Arg::optional("every", ArgKind::Bool, "Also use this Log Format as the Source File's Log Format of every file, like \"Use ‹format› for every file\"; false keeps their formats. Never shows a card."),
    SPACE,
];

const RELOAD_ARGS: &[Arg] = &[SPACE];

/// The Log Space group's Commands (Open Files… is the Workspace's, in `palette_ui::builtin`).
pub fn commands() -> Vec<Command> {
    let v = |id: &'static str, title: &'static str, run: fn(&Ctx) -> Result<Value, String>| Command { log_only: true, ..Command::view(id, "Log Space", title, run) };
    vec![
        Command { asks: true, args: RENAME_ARGS, ..v("log_space.rename", "Rename…", rename) },
        Command { asks: true, args: ADD_ARGS, ..v("log_space.add_files", "Add Files…", add_files) },
        Command { args: REMOVE_ARGS, palette: false, ..v("log_space.remove_file", "Remove File", remove_file) },
        Command { args: FORMAT_ARGS, palette: false, ..v("log_space.set_format", "Set Log Format", set_format) },
        Command { args: RELOAD_ARGS, ..v("log_space.reload", "Read Files Again", reload) },
    ]
}

// ----- Open Files… ------------------------------------------------------------

/// `paths` as files on this computer: `~/` expanded, each one there (else
/// `Err` names those that are not), a folder giving its files (`folders`).
fn files_of(cx: &Ctx, folders: bool) -> Result<Vec<PathBuf>, String> {
    let given: Vec<String> = cx.arg("paths").and_then(Value::as_array).map(|a| a.iter().filter_map(|p| p.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let mut files = Vec::new();
    let mut missing = Vec::new();
    for g in given {
        let p = crate::picker::expand(g.trim());
        if p.is_dir() && folders {
            files.extend(folder_files(&p));
        } else if p.is_file() {
            files.push(p);
        } else if p.is_dir() {
            return Err(format!("{g} is a folder: give its files"));
        } else {
            missing.push(g);
        }
    }
    if !missing.is_empty() {
        return Err(format!("no file at {}", missing.join(", ")));
    }
    if files.is_empty() {
        return Err("nothing to open: no files there".into());
    }
    Ok(files)
}

fn names_arg(cx: &Ctx) -> Vec<String> {
    cx.arg("names").and_then(Value::as_array).map(|a| a.iter().filter_map(|n| n.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn int_arg(cx: &Ctx, name: &str) -> Option<i64> {
    cx.arg(name).and_then(Value::as_i64)
}

/// Open Files…: `paths` open as a new Log Space (Static, or Live with
/// `kind` live), or into the Log Space `into`, as the Open picker opens
/// them. Without `paths` (a Shortcut, the Command Palette) the Open picker
/// shows; its Open ends in the same reading (`picker_ui::open_local`,
/// `live::follow_local`). The lines are read in the background: `rows` come
/// later (`get_state`).
pub fn open_files(cx: &Ctx) -> Result<Value, String> {
    if !cx.has_args() {
        cx.window()?.open_picker();
        return Ok(Value::Null);
    }
    let w = cx.w;
    let live = cx.text("kind") == Some("live");
    let files = files_of(cx, !live)?;
    let name = cx.text("name").map(str::trim).filter(|n| !n.is_empty()).map(str::to_string);
    let names = names_arg(cx);
    let into = match int_arg(cx, "into") {
        None => None,
        Some(id) => {
            let id = id as u64;
            let kind = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| e.kind)).ok_or_else(|| format!("there is no Log Space {id}"))?;
            match (kind, live) {
                (SpaceKind::Static, false) => {}
                (SpaceKind::Live, true) => {}
                (SpaceKind::Live, false) => return Err(format!("Log Space {id} is Live: it follows files, open them with kind live")),
                _ => return Err(format!("Log Space {id} cannot follow files of this computer")),
            }
            Some(id)
        }
    };
    let shown: Vec<String> = files.iter().map(|p| p.display().to_string()).collect();
    if live {
        crate::live::follow_local(w, files, into, name, names);
    } else {
        crate::picker_ui::open_local(w, files, into, name, names);
    }
    Ok(json!({ "opening": shown, "kind": if live { "live" } else { "static" }, "into": into }))
}

// ----- the Log Space group ----------------------------------------------------

/// The Log Space a Command acts on: `space`, else the one the View shows.
fn space_of(cx: &Ctx) -> Result<SpaceEntry, String> {
    let id = match int_arg(cx, "space") {
        Some(id) => id as u64,
        None => cx.tab_view()?.file.with_untracked(|f| f.as_ref().map(|f| f.id)).ok_or(NO_LOG)?,
    };
    cx.w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).cloned()).ok_or_else(|| format!("there is no Log Space {id}"))
}

/// File `file` of `e`, checked: its place.
fn file_of(e: &SpaceEntry, i: i64) -> Result<usize, String> {
    let n = e.sources.len();
    usize::try_from(i).ok().filter(|&i| i < n).ok_or_else(|| format!("{} has {n} files: `file` is from 0 to {}", e.name, n.saturating_sub(1)))
}

/// Rename…: the Log Space (or its file `file`) is called `name`. Without
/// `name` the Rename card asks; its Enter calls this again with it.
pub(crate) fn rename(cx: &Ctx) -> Result<Value, String> {
    let e = space_of(cx)?;
    let t = match int_arg(cx, "file") {
        Some(i) => Target::File(e.id, file_of(&e, i)?),
        None => Target::Space(e.id),
    };
    let Some(new) = cx.text("name").map(str::trim) else {
        crate::space_ask::rename(cx.window()?, t);
        return Ok(Value::Null);
    };
    if new.is_empty() {
        return Err("`name` is empty".into());
    }
    if let Target::File(..) = t {
        if e.loaded.is_none() {
            return Err(format!("{} is not open: its files' names change while a tab reads it", e.name));
        }
    }
    cx.w.rename(t, new.to_string());
    Ok(json!({ "space": e.id, "name": new }))
}

/// Add Files…: `paths` join the Static Log Space, which reads them with
/// the files it has. Without, the Open picker with it picked as where the
/// files go (its Open reads them the same way).
fn add_files(cx: &Ctx) -> Result<Value, String> {
    let e = space_of(cx)?;
    if e.kind == SpaceKind::Live {
        return Err(format!("{} is Live: it follows files (Live: Follow other files…)", e.name));
    }
    if cx.arg("paths").is_none() {
        cx.window()?.open_picker_into(e.id);
        return Ok(Value::Null);
    }
    let files = files_of(cx, true)?;
    let shown: Vec<String> = files.iter().map(|p| p.display().to_string()).collect();
    crate::picker_ui::open_local(cx.w, files, Some(e.id), None, names_arg(cx));
    Ok(json!({ "space": e.id, "adding": shown }))
}

/// Remove File: file `file` leaves the Log Space (it stays on disk); the
/// Log Space reads the others again.
fn remove_file(cx: &Ctx) -> Result<Value, String> {
    let e = space_of(cx)?;
    let i = file_of(&e, int_arg(cx, "file").ok_or("missing `file`")?)?;
    if e.sources.len() < 2 {
        return Err(format!("{} has one file: remove the Log Space instead (Workspace: Remove Log Space)", e.name));
    }
    if e.loaded.is_none() {
        return Err(format!("{} is not open: open a tab on it first", e.name));
    }
    let name = e.names.get(i).cloned().unwrap_or_default();
    cx.w.remove_file(e.id, i);
    Ok(json!({ "space": e.id, "removed": name }))
}

/// Set Log Format: the Log Space reads with `format`, as its Log Format menu
/// sets it, and what reads with it is read again; with `every` true every
/// file also takes it as its Source File's Log Format ("Use ‹format› for every
/// file"), false keeps theirs, and no card asks (ADR-0029). `file` in a Log
/// Space of several files: that file's Source File's Log Format (read when it
/// shows alone); a Log Space of one file: that file's own (ADR-0022).
fn set_format(cx: &Ctx) -> Result<Value, String> {
    use crate::log_format_ui::Every;
    let e = space_of(cx)?;
    let typed = cx.text("format").map(str::trim).ok_or("missing `format`")?;
    let lib = crate::formats::library();
    let (choice, what) = if typed.eq_ignore_ascii_case("Auto-detect") {
        (FormatChoice::AutoDetect, "Auto-detect".to_string())
    } else {
        let f = lib.iter().find(|f| f.name == typed || f.id == typed).or_else(|| lib.iter().find(|f| f.name.eq_ignore_ascii_case(typed))).ok_or_else(|| format!("there is no Log Format \"{typed}\""))?;
        (FormatChoice::Format(f.id.clone()), f.name.clone())
    };
    let every = cx.flag("every").unwrap_or(false);
    let file = match int_arg(cx, "file") {
        Some(i) => Some(file_of(&e, i)?),
        // One file: its own Log Format (ADR-0022).
        None if e.sources.len() == 1 => Some(0),
        None => None,
    };
    match file {
        // Several files: the Source File's Log Format of that file (ADR-0029).
        Some(i) if e.sources.len() > 1 => crate::log_format_ui::set_source_format(cx.w, e.id, i, choice),
        Some(i) => {
            let path = e.sources.get(i).and_then(|s| s.local_path()).ok_or_else(|| format!("file {i} of {} is not on this computer", e.name))?;
            crate::log_format_ui::set_file_format(cx.w, &path, choice);
        }
        None => crate::log_format_ui::set_space_format(cx.w, e.id, choice, if every { Every::Yes } else { Every::No }),
    }
    Ok(json!({ "space": e.id, "format": what, "file": file, "every": file.is_none() && every }))
}

/// Read Files Again: a Static Log Space's files are read again as they are
/// on disk now (a Live one follows them already).
fn reload(cx: &Ctx) -> Result<Value, String> {
    let e = space_of(cx)?;
    if e.kind == SpaceKind::Live {
        return Err(format!("{} is Live: it follows its files as they grow", e.name));
    }
    if e.loaded.is_none() {
        return Err(format!("{} is not open: opening a tab on it reads it", e.name));
    }
    cx.w.load_planned(e.id, false, Rc::new(|e: &SpaceEntry| Some(e.clone())));
    Ok(cx.note(format!("Reading {} again", e.name)))
}
