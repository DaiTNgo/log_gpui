//! The Log Format editor tab: the format's name, the file names it applies
//! to on its own, which open Log Spaces use it; its template, compiled at
//! every keystroke (`log_core::log_format::compile_template`) with each field
//! in its color, or red with the reason when it cannot be read; the fields
//! and the column each fills; a preview over the first 20 lines of an open
//! file that uses it (else sample lines), each field in its color. Save
//! keeps it (`formats`) and opens again the Log Spaces whose files use it,
//! so they are read with it. Closing the tab with changes not saved asks
//! Save / Discard / Cancel in a bar over the editor. On the right: templates
//! to start from and the Format Tokens.

use crate::cmd_args::{Arg, ArgKind};
use crate::cmd_ctx::Ctx;
use crate::formats;
use crate::kit::*;
use crate::prefs::SetPage;
use crate::state::*;
use crate::space::Space;
use std::sync::Arc;
use log_core::log_format::{CompiledFormat, FIXED_FIELDS, FormatChoice, LogFormat, TOKENS, alone_format, compile_template, glob_matches, preview_format};
use std::collections::BTreeMap;
use std::rc::Rc;
use nsh_core::element::input;
use nsh_core::prelude::*;
use std::io::BufRead;
use serde_json::{Value, json};
use std::path::Path;

/// The editor's top bar: as tall as a text field.
const TOP_H: f32 = size::FIELD_H;
/// The fields and buttons of the editor's form: as tall as a small bar, a
/// size up from `size::BTN`.
const CTRL_H: f32 = size::SMALL_BAR_H;
/// The editor's column: a reading width for the form, Fields and Preview,
/// and its margins (a page, not a panel: wider than any `sp` step).
const MAIN_MAX_W: f32 = 900.0;
const MAIN_PX: f32 = 32.0;
const MAIN_PB: f32 = 40.0;
/// The room above each block of the editor (Template, Fields, Preview).
const BLOCK_GAP: f32 = 22.0;
/// The Name field.
const NAME_W: f32 = 220.0;
/// The Fields table's Field and Token columns, and its "Read on" column.
const FIELD_COL_W: f32 = 150.0;
const READ_ON_W: f32 = 110.0;
/// A field's color square in the Fields table.
const SWATCH: f32 = 10.0;
/// The Preview's line numbers (up to 20 lines, room for four digits).
const LINE_NO_W: f32 = 44.0;
/// The right side: templates to start from and the Format Tokens.
const ASIDE_W: f32 = 270.0;
/// Save's narrowest: "Save · re-reads 10 files" fits, so Saved / Save and a
/// count of files that changes do not move Revert (ticket 22).
const SAVE_MIN_W: f32 = 184.0;
/// The slot of the state text by the buttons: its longest sentence fits, so
/// the note left of it does not move as the state changes (ticket 22).
const STATE_W: f32 = 340.0;

/// A format being edited, by the name its tab opened with.
#[derive(Clone, PartialEq, Debug)]
pub struct Draft {
    /// The name in the tab (`Page::LogFormat`).
    pub page: String,
    /// The format's id; empty for a new one, until it is saved.
    pub id: String,
    pub name: String,
    pub globs: String,
    pub template: String,
    /// The last template that compiled: the preview shows it while the one typed does not.
    pub good: String,
    /// Name, globs and template as saved.
    pub saved: (String, String, String),
}

impl Draft {
    pub fn dirty(&self) -> bool {
        (self.name.as_str(), self.globs.as_str(), self.template.as_str()) != (self.saved.0.as_str(), self.saved.1.as_str(), self.saved.2.as_str())
    }
}

/// The state of the Log Format tabs, one field of `Ws`.
#[derive(Clone, Copy)]
pub struct FormatState {
    pub drafts: Signal<Vec<Draft>>,
    /// The tab whose close waits for Save / Discard / Cancel.
    pub ask: Signal<Option<String>>,
    /// Bumped at every save, so lists of the library show it.
    pub lib: Signal<u64>,
    /// Why the last Save did not happen (a name taken or empty).
    pub note: Signal<String>,
    /// The file each tab previews (by page), when the user picked one.
    pub preview: Signal<Vec<(String, std::path::PathBuf)>>,
    /// What "Find a token" has typed.
    pub tok_q: Signal<String>,
    /// "+ Custom token": its form shows; the name and regex typed.
    pub custom: Signal<Option<(String, String)>>,
    /// Where each tab (by page) was opened from, when it says so at its top:
    /// a Log Space of several files, or a file row of one.
    pub origin: Signal<Vec<(String, Origin)>>,
}

/// Where a Log Format's editor was opened from (ADR-0022).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    /// The status bar chip of a Log Space of several files: the Log Space's format.
    Space(u64),
    /// The status bar chip while file `.1` of the Log Space `.0` is Shown
    /// Alone: the format that file reads alone with in that Log Space (ADR-0029).
    File(u64, usize),
}

impl FormatState {
    pub fn new() -> Self {
        FormatState { drafts: signal(Vec::new()), ask: signal(None), lib: signal(0), note: signal(String::new()), preview: signal(Vec::new()), tok_q: signal(String::new()), custom: signal(None), origin: signal(Vec::new()) }
    }
}

fn set_origin(w: Ws, page: &str, origin: Option<Origin>) {
    w.fmt.origin.update(|v| {
        v.retain(|(p, _)| p != page);
        if let Some(o) = origin {
            v.push((page.to_string(), o));
        }
    });
}

fn origin_of(w: Ws, page: &str) -> Option<Origin> {
    w.fmt.origin.with(|v| v.iter().find(|(p, _)| p == page).map(|(_, o)| *o))
}

fn draft(w: Ws, page: &str) -> Option<Draft> {
    w.fmt.drafts.with(|v| v.iter().find(|d| d.page == page).cloned())
}

fn edit(w: Ws, page: &str, f: impl FnOnce(&mut Draft)) {
    w.fmt.drafts.update(|v| {
        if let Some(d) = v.iter_mut().find(|d| d.page == page) {
            f(d);
            if compile_template(&d.template).is_ok() {
                d.good = d.template.clone();
            }
        }
    });
}

fn draft_of(f: &LogFormat) -> Draft {
    let globs = f.globs.join(", ");
    Draft { page: f.name.clone(), id: f.id.clone(), name: f.name.clone(), globs: globs.clone(), template: f.template.clone(), good: f.template.clone(), saved: (f.name.clone(), globs, f.template.clone()) }
}

/// Opens the editor of the format named `name` (its tab, if it is open).
pub fn open(w: Ws, name: &str) {
    if draft(w, name).is_none() {
        let Some(f) = formats::library().into_iter().find(|f| f.name == name) else { return };
        w.fmt.drafts.update(|v| v.push(draft_of(&f)));
    }
    w.show_page(Page::LogFormat(name.to_string()));
}

/// "+ New Log Format": an editor of a format that is not saved yet.
pub fn new_format(w: Ws) {
    let lib = formats::library();
    let taken = |n: &str| lib.iter().any(|f| f.name.eq_ignore_ascii_case(n)) || draft(w, n).is_some();
    let base = "New Log Format";
    let name = if !taken(base) { base.to_string() } else { (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap() };
    let template = "%{TIMESTAMP:timestamp} %{LEVEL:level} %{GREEDY:message}".to_string();
    w.fmt.drafts.update(|v| {
        v.push(Draft { page: name.clone(), id: String::new(), name: name.clone(), globs: String::new(), template: template.clone(), good: template, saved: Default::default() })
    });
    w.show_page(Page::LogFormat(name));
}

/// Called before the tab of `p` closes: `true` keeps it open and asks first (changes not saved).
pub fn ask_before_close(w: Ws, p: &Page) -> bool {
    let Page::LogFormat(n) = p else { return false };
    if draft(w, n).is_some_and(|d| d.dirty()) {
        w.fmt.ask.set(Some(n.clone()));
        w.show_page(p.clone());
        return true;
    }
    w.fmt.drafts.update(|v| v.retain(|d| &d.page != n));
    if w.fmt.ask.with(|a| a.as_deref() == Some(n.as_str())) {
        w.fmt.ask.set(None);
    }
    false
}

/// The open Log Spaces with files that use the format `id`: (space, how many of its files).
pub fn users(spaces: &[SharedSpace], id: &str) -> Vec<(String, usize)> {
    spaces
        .iter()
        .filter_map(|s| {
            // Every file reads with the format the Log Space reads with (ADR-0022).
            let n = if s.space.reading.format.as_ref().is_some_and(|f| f.id == id) { s.space.files.len() } else { 0 };
            (n > 0).then(|| (s.space.name.clone(), n))
        })
        .collect()
}

/// The Log Space `id` as read, when it has several files (its own Log Format reads them).
fn merged_space(w: Ws, id: u64) -> Option<SharedSpace> {
    w.loaded_space_untracked(id).filter(|s| s.space.is_merged())
}

/// The Log Format the shown Log Space reads with (ADR-0022): the file's own
/// in a Log Space of one file, the Log Space's in one of several (a file of
/// it shown alone too). None: Auto-detect.
pub fn space_format(w: Ws) -> Option<String> {
    w.fmt.lib.get();
    // A file Shown Alone (`part` Some): its `Space` is the one built for that
    // file, so its `reading.format` is what that file reads with alone. Else
    // the Log Space's, or the file's own in one of a single file.
    w.file.with(|f| f.as_ref().and_then(|sp| sp.space.reading.format.as_ref().map(|f| f.name.clone())))
}

/// The status bar's Log Format button: the format the shown Log Space reads with.
pub fn open_space_format(w: Ws) {
    let Some((id, part)) = w.file.with_untracked(|f| f.as_ref().map(|f| (f.id, f.part))) else { return };
    if merged_space(w, id).is_some() {
        // A file Shown Alone: the format it reads alone with (ADR-0029), not the Log Space's.
        if let Some(i) = part {
            return open_source_log_format(w, id, i);
        }
        return open_space_log_format(w, id);
    }
    match untracked(|| space_format(w)) {
        Some(name) => open_from(w, &name, None),
        None => crate::settings::open(w, SetPage::Formats),
    }
}

/// What "Log Format: Edit for This File…" takes instead of asking.
pub const EDIT_ARGS: &[Arg] = &[Arg::required("format", ArgKind::Text, "The Log Format whose editor opens, by name or id (get_state with include log_formats lists them).")];

/// Log Format: Edit for This File…: the editor of `format` opens (said to
/// be the Log Space's own when the Log Space shown reads several files).
/// Without (a Shortcut, the Command Palette), the editor of the format the
/// Log Space shown reads with, or the formats to pick one from
/// ([`open_space_format`]). A page of the window: only on the View shown.
/// To make a Log Space read with a format: "Log Space: Set Log Format".
pub fn edit_this(cx: &Ctx) -> Result<Value, String> {
    let w = cx.window()?;
    let Some(typed) = cx.text("format").map(str::trim) else {
        open_space_format(w);
        return Ok(Value::Null);
    };
    let lib = formats::library();
    let f = lib.iter().find(|f| f.name == typed || f.id == typed).or_else(|| lib.iter().find(|f| f.name.eq_ignore_ascii_case(typed))).ok_or_else(|| format!("there is no Log Format \"{typed}\""))?;
    open_from(w, &f.name, edit_origin(w, &f.id));
    Ok(json!({ "format": f.name }))
}

/// Where the editor of the format `format_id` is opened from, when what shows
/// reads with it in a Log Space of several files: the Log Space itself, or
/// (while a file is Shown Alone) that file.
fn edit_origin(w: Ws, format_id: &str) -> Option<Origin> {
    let (id, part, reads) = w.file.with_untracked(|f| f.as_ref().map(|f| (f.id, f.part, f.space.reading.format.as_ref().is_some_and(|x| x.id == format_id))))?;
    if !reads || merged_space(w, id).is_none() {
        return None;
    }
    Some(match part {
        Some(i) => Origin::File(id, i),
        None => Origin::Space(id),
    })
}

/// The chip while file `i` of the Log Space `id` is Shown Alone: the editor of
/// the format it reads alone with, saying so; while that is Auto-detect, the
/// formats to pick one from.
pub fn open_source_log_format(w: Ws, id: u64, i: usize) {
    match untracked(|| space_format(w)) {
        Some(name) => open_from(w, &name, Some(Origin::File(id, i))),
        None => choose_source_format(w, id, i),
    }
}

/// "Log Format…" of a Log Space of several files: the editor of its own Log
/// Format, saying so; while it reads by Auto-detect, the formats to pick one from.
pub fn open_space_log_format(w: Ws, id: u64) {
    let Some(sp) = merged_space(w, id) else { return };
    match sp.space.reading.format.as_ref() {
        Some(f) => open_from(w, &f.name.clone(), Some(Origin::Space(id))),
        None => choose_space_format(w, id),
    }
}

/// The status bar's Log Format button: a menu of Auto-detect and the formats the
/// shown Log Space (or file) reads with, the current one checked, and the way to
/// the editor of that format (the Log Formats page of Settings for Auto-detect) at its end.
pub fn choose_shown_format(w: Ws) {
    let Some((id, part)) = w.file.with_untracked(|f| f.as_ref().map(|f| (f.id, f.part))) else { return };
    let mut items = if merged_space(w, id).is_some() {
        match part {
            Some(i) => source_format_items(w, id, i),
            None => space_format_items(w, id),
        }
    } else {
        match w.file.with_untracked(|f| f.as_ref().and_then(|f| f.space.files.first().map(|x| x.path.clone()))) {
            Some(path) => file_format_items(w, &path),
            None => Vec::new(),
        }
    };
    items.push(nsh_core::element::desktop::MenuItem::separator());
    items.push(nsh_core::element::desktop::MenuItem::new("Log Format settings…").on_select(move || open_space_format(w)));
    let _ = nsh_core::element::desktop::popup_menu(items);
}

/// Opens the editor of the format `name`, saying at its top where it was opened from.
fn open_from(w: Ws, name: &str, origin: Option<Origin>) {
    open(w, name);
    if draft(w, name).is_some() {
        set_origin(w, name, origin);
    }
}

/// The formats a Log Space of several files can read with, the one it reads with checked.
pub fn choose_space_format(w: Ws, id: u64) {
    let _ = nsh_core::element::desktop::popup_menu(space_format_items(w, id));
}

/// Auto-detect and every Log Format, `now` (a format's id; None: Auto-detect) checked; `pick` sets one.
fn format_items(now: Option<String>, pick: impl Fn(log_core::log_format::FormatChoice) + Clone + 'static) -> Vec<nsh_core::element::desktop::MenuItem> {
    use nsh_core::element::desktop::MenuItem;
    let p = pick.clone();
    let mut items = vec![MenuItem::new("Auto-detect").checked(now.is_none()).on_select(move || p(FormatChoice::AutoDetect))];
    for f in formats::library() {
        let on = now.as_deref() == Some(f.id.as_str());
        let (choice, p) = (FormatChoice::Format(f.id.clone()), pick.clone());
        items.push(MenuItem::new(f.name.clone()).checked(on).on_select(move || p(choice.clone())));
    }
    items
}

/// The Log Format submenu of a Log Space of several files: the format it reads every file with.
pub fn space_format_items(w: Ws, id: u64) -> Vec<nsh_core::element::desktop::MenuItem> {
    // A Live Log Space says what it reads with itself, tab or not.
    let now = crate::live::reading_format_id(id).unwrap_or_else(|| merged_space(w, id).and_then(|s| s.space.reading.format.as_ref().map(|f| f.id.clone())));
    format_items(now, move |c| set_space_format(w, id, c, Every::Ask))
}

/// The formats file `i` of a Log Space of several files can read alone with,
/// the one it reads with now checked ([`Space::alone_reading`]).
pub fn choose_source_format(w: Ws, id: u64, i: usize) {
    let _ = nsh_core::element::desktop::popup_menu(source_format_items(w, id, i));
}

/// The Log Format submenu of a file row of a Log Space of several files (ADR-0029):
/// the format that file reads with when Shown Alone, ticked. A pick is the
/// Source File's Log Format ([`set_source_format`]): the whole Log Space and
/// the file's own Log Format do not change.
pub fn source_format_items(w: Ws, id: u64, i: usize) -> Vec<nsh_core::element::desktop::MenuItem> {
    let lib = formats::library();
    let files = file_refs(w, id);
    let now = alone_reads(w, id, &lib, &files).into_iter().nth(i).flatten().map(|f| f.id);
    format_items(now, move |c| set_source_format(w, id, i, c))
}

/// The Log Format submenu of a file (a Log Space of one file, or a file
/// row of one of several): the file's own format, used when it is opened on its own.
pub fn file_format_items(w: Ws, path: &std::path::Path) -> Vec<nsh_core::element::desktop::MenuItem> {
    let now = formats::format_for(&formats::library(), path).map(|f| f.id);
    let path = path.to_path_buf();
    format_items(now, move |c| set_file_format(w, &path, c))
}

/// The file at `path` reads with `choice` on its own from now on: the Log
/// Spaces of only that file read it again. A Log Space of several files
/// keeps reading it with its own format (ADR-0022).
pub fn set_file_format(w: Ws, path: &std::path::Path, choice: log_core::log_format::FormatChoice) {
    let lib = formats::library();
    let what = choice.format(&lib).map_or("Auto-detect".to_string(), |f| f.name.clone());
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if let Err(e) = formats::choose_for(path, choice) {
        w.say(format!("Could not keep the Log Format of {name}: {e}"));
        return;
    }
    w.say(format!("{name} reads with {what}"));
    let alone: Vec<u64> = w.spaces.with_untracked(|v| {
        v.iter().filter_map(|e| e.loaded.as_ref().filter(|s| !s.is_merged() && s.files.first().is_some_and(|f| f.path == path)).map(|_| e.id)).collect()
    });
    for id in alone {
        w.load_planned(id, false, std::rc::Rc::new(|e: &crate::saved::SpaceEntry| Some(e.clone())));
    }
    // The Live files of that name (a Live file's own is kept by its name).
    crate::live::file_format_changed(w, &path.to_string_lossy());
}

/// Whether choosing a Log Format for a Log Space of several files asks "Use
/// ‹format› for every file?" when some files read alone with another one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Every {
    /// Asks (the card of `space_ask`) when some file reads alone with another format: what the menus do.
    Ask,
    /// Writes the format for every file too, with no card.
    Yes,
    /// Writes nothing for the files, and does not ask.
    No,
}

/// What the Source File's Log Formats and the Log Space's Log Format were
/// before a change: what its Undo puts back.
struct Before {
    space: Option<FormatChoice>,
    files: BTreeMap<usize, FormatChoice>,
    live: BTreeMap<String, FormatChoice>,
}

impl Before {
    fn undo(self, id: u64) -> Undo {
        Undo::Format { id, space: self.space, files: self.files, live: self.live }
    }
}

/// How the Log Space `id` is kept now: its Log Format, and its Source File's
/// Log Formats (by place in a Static one, by name in a Live one).
fn snapshot(w: Ws, id: u64) -> Before {
    let (space, files) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| (e.format.clone(), e.file_formats.clone())).unwrap_or_default());
    match crate::live::source_formats(id) {
        // A Live Log Space says what it reads with itself: with none kept, the one applied.
        Some(live) => {
            let space = space.or_else(|| crate::live::reading_format_id(id).map(|f| f.map_or(FormatChoice::AutoDetect, FormatChoice::Format)));
            Before { space, files: BTreeMap::new(), live }
        }
        None => Before { space, files, live: BTreeMap::new() },
    }
}

/// A file of the Log Space `id`: its name, its key in a Live Log Space (its
/// name there, `format_key`; empty in a Static one) and its path (a Static
/// file on this computer).
struct FileRef {
    name: String,
    key: String,
    path: Option<std::path::PathBuf>,
}

/// The key a Live file's Source File's Log Format is kept by (`LiveFile::format_key`).
fn live_key(f: &crate::live::FileInfo) -> String {
    use crate::device::Follow;
    match &f.what {
        Follow::File(p) => crate::live::held::key_of_path(p),
        Follow::Command(c) => crate::live::command_name(c),
        Follow::Tab(_) | Follow::UrlPattern(_) => crate::live::held::BROWSER_KEY.to_string(),
        Follow::Logcat(_) => crate::live::held::LOGCAT_KEY.to_string(),
    }
}

/// The files of the Log Space `id`, in order: as it follows or reads them, else as it keeps them.
fn file_refs(w: Ws, id: u64) -> Vec<FileRef> {
    if let Some(files) = w.live.info.with_untracked(|m| m.get(&id).map(|i| i.files.iter().map(|f| FileRef { name: f.name.clone(), key: live_key(f), path: None }).collect::<Vec<_>>())) {
        return files;
    }
    if let Some(s) = w.loaded_space_untracked(id) {
        return s.space.files.iter().map(|f| FileRef { name: f.name.clone(), key: String::new(), path: Some(f.path.clone()) }).collect();
    }
    w.spaces.with_untracked(|v| {
        v.iter()
            .find(|e| e.id == id)
            .map(|e| e.sources.iter().enumerate().map(|(i, s)| FileRef { name: e.names.get(i).cloned().unwrap_or_default(), key: String::new(), path: s.local_path() }).collect())
            .unwrap_or_default()
    })
}

/// The Log Format each of `files` reads with when Shown Alone, in their
/// order (None: Auto-detect): its Source File's Log Format, else its own
/// (`alone_format`, the same rule the Log Space is read by, [`Space::alone_reading`]).
fn alone_reads(w: Ws, id: u64, lib: &[LogFormat], files: &[FileRef]) -> Vec<Option<LogFormat>> {
    let live = crate::live::source_formats(id);
    let places = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| e.file_formats.clone()).unwrap_or_default());
    files
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let source = match &live {
                Some(m) => m.get(&f.key),
                None => places.get(&i),
            };
            let at = f.path.clone().unwrap_or_else(|| std::path::PathBuf::from(&f.key));
            let own = formats::format_for(lib, &at);
            alone_format(lib, source, own.as_ref()).cloned()
        })
        .collect()
}

fn what_of(lib: &[LogFormat], choice: &FormatChoice) -> String {
    choice.format(lib).map_or("Auto-detect".to_string(), |f| f.name.clone())
}

/// What a write to a Static Log Space's entry changes: its Log Format
/// (`space`; the outer None: leave it) and its Source File's Log Formats.
#[derive(Clone)]
struct Edit {
    space: Option<Option<FormatChoice>>,
    files: Option<Files>,
}

#[derive(Clone)]
enum Files {
    /// File `.0` reads alone with `.1`.
    Set(usize, FormatChoice),
    /// Every file reads alone with it (Auto-detect included).
    All(FormatChoice),
    /// Exactly these (an Undo).
    Put(BTreeMap<usize, FormatChoice>),
}

impl Edit {
    fn put_space(&self, e: &mut crate::saved::SpaceEntry) {
        if let Some(s) = &self.space {
            e.format = s.clone();
        }
    }

    fn put_files(&self, e: &mut crate::saved::SpaceEntry) {
        match &self.files {
            None => {}
            Some(Files::Set(i, c)) => {
                e.file_formats.insert(*i, c.clone());
            }
            Some(Files::All(c)) => e.file_formats = (0..e.sources.len()).map(|i| (i, c.clone())).collect(),
            Some(Files::Put(m)) => e.file_formats = m.clone(),
        }
    }
}

/// Writes `edit` to the Static Log Space `id` and reads it again when it is
/// read now (one read for both: the Log Space's Log Format and its files').
/// The Source File's Log Formats go in the entry at once, so a read that
/// ends later keeps them; the Log Format goes by the read, as it always did.
fn write_static(w: Ws, id: u64, edit: Edit) {
    let loaded = w.loaded_space_untracked(id).is_some();
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == id) {
            edit.put_files(e);
            if !loaded {
                edit.put_space(e);
            }
        }
    });
    crate::saved::schedule_save(w);
    if loaded {
        // A file of it Shown Alone stays so: it is read again with its format.
        let part = w.file.with_untracked(|f| f.as_ref().filter(|f| f.id == id).and_then(|f| f.part));
        w.load_planned_at(
            id,
            false,
            part,
            Rc::new(move |e: &crate::saved::SpaceEntry| {
                let mut e = e.clone();
                edit.put_space(&mut e);
                edit.put_files(&mut e);
                Some(e)
            }),
        );
    }
}

/// The Log Space `id` reads every file with `choice` from now on (ADR-0022):
/// they are read again, with the status line's progress. Each Source File's
/// Log Format is left as it is, unless `every` writes `choice` for all of them
/// (ADR-0029): `Ask` opens the card "Use ‹format› for every file?" when some
/// file reads alone with another format, and `every_file` does it on the
/// button. One Undo takes back both ([`apply_every`] keeps it).
pub fn set_space_format(w: Ws, id: u64, choice: FormatChoice, every: Every) {
    let lib = formats::library();
    let what = what_of(&lib, &choice);
    let name = w.name_of(id).unwrap_or_default();
    let files = file_refs(w, id);
    // The files that read alone with a format other than `choice`: (file, format).
    let target = choice.format(&lib).map(|f| f.id.clone());
    let differ: Vec<(String, String)> = alone_reads(w, id, &lib, &files)
        .into_iter()
        .zip(&files)
        .filter(|(f, _)| f.as_ref().map(|f| &f.id) != target.as_ref())
        .map(|(f, file)| (file.name.clone(), f.map_or("Auto-detect".to_string(), |f| f.name)))
        .collect();
    let before = snapshot(w, id);
    let all = every == Every::Yes;
    if crate::live::source_formats(id).is_some() {
        crate::live::set_format(w, id, choice.clone());
        if all {
            let keys: BTreeMap<String, FormatChoice> = files.iter().map(|f| (f.key.clone(), choice.clone())).collect();
            crate::live::set_source_formats(w, id, keys);
        }
    } else {
        write_static(w, id, Edit { space: Some(Some(choice.clone())), files: all.then(|| Files::All(choice.clone())) });
    }
    let n = files.len();
    w.did(if all { format!("{name} and each of its {n} files read with {what}") } else { format!("{name} reads its {n} files with {what}") }, before.undo(id));
    if every == Every::Ask && n > 1 && !differ.is_empty() {
        crate::space_ask::every_file(w, id, choice, differ);
    }
}

/// "Use ‹format› for every file" (the card): every file of the Log Space `id`
/// reads alone with `choice` from now on, Auto-detect included; the Log
/// Space's Log Format was set already ([`set_space_format`]). The Undo that
/// call left holds the files as they were, so it is the one taken again (a
/// toast with its Undo): one ⌘Z puts back the Log Space and its files. Files
/// added later get nothing, and no File's Own Log Format changes.
pub fn apply_every(w: Ws, id: u64, choice: FormatChoice) {
    let lib = formats::library();
    let what = what_of(&lib, &choice);
    let name = w.name_of(id).unwrap_or_default();
    // The entry of the Log Format just chosen, if it is still the newest.
    let mut kept = None;
    w.undo_stack.update(|v| {
        if matches!(v.last(), Some(Undo::Format { id: i, .. }) if *i == id) {
            kept = v.pop();
        }
    });
    let undo = kept.unwrap_or_else(|| snapshot(w, id).undo(id));
    if crate::live::source_formats(id).is_some() {
        let keys: BTreeMap<String, FormatChoice> = file_refs(w, id).into_iter().map(|f| (f.key, choice.clone())).collect();
        crate::live::set_source_formats(w, id, keys);
    } else {
        write_static(w, id, Edit { space: None, files: Some(Files::All(choice)) });
    }
    w.did(format!("{name}: every file reads alone with {what} too"), undo);
}

/// File `i` of the Log Space `id` (of several files) reads alone with `choice`
/// from now on, in this Log Space only (ADR-0029): what the whole Log Space
/// shows and the file's own Log Format do not change; the file is read again
/// when it is Shown Alone. A Live Log Space keeps it by the file's name.
/// ⌘Z takes it back.
pub fn set_source_format(w: Ws, id: u64, i: usize, choice: FormatChoice) {
    let lib = formats::library();
    let files = file_refs(w, id);
    let Some(file) = files.get(i) else { return };
    let said = format!("{} reads alone with {}", file.name, what_of(&lib, &choice));
    let before = snapshot(w, id);
    if crate::live::source_formats(id).is_some() {
        if !crate::live::set_source_format(w, id, &file.key.clone(), choice) {
            return;
        }
    } else {
        if before.files.get(&i) == Some(&choice) {
            w.say(said);
            return;
        }
        write_static(w, id, Edit { space: None, files: Some(Files::Set(i, choice)) });
    }
    w.did(said, before.undo(id));
}

/// Undo of a Log Format change: the Log Space's Log Format and its Source
/// File's Log Formats are put back together (a Live Log Space's by name), and
/// the files are read again as needed.
pub fn put_formats_back(w: Ws, id: u64, space: Option<FormatChoice>, files: BTreeMap<usize, FormatChoice>, live: BTreeMap<String, FormatChoice>) {
    if crate::live::source_formats(id).is_some() {
        crate::live::set_source_formats(w, id, live);
        if let Some(c) = space {
            let applied = match &c {
                FormatChoice::Format(f) => Some(f.clone()),
                FormatChoice::AutoDetect => None,
            };
            if crate::live::reading_format_id(id) != Some(applied) {
                crate::live::set_format(w, id, c);
            }
        }
        return;
    }
    write_static(w, id, Edit { space: Some(space), files: Some(Files::Put(files)) });
}

/// "Open in new Log Space" on file `i` of the Log Space `id` (at `path`, called
/// `name`): the new Log Space reads that file with the format it reads alone
/// with here, when it has a Source File's Log Format (ADR-0029), else as before.
pub fn open_file_in_new_space(w: Ws, id: u64, i: usize, path: std::path::PathBuf, name: String) {
    let kept = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).and_then(|e| e.file_formats.get(&i).cloned()));
    let Some(choice) = kept else {
        return w.open_space_as(vec![path], None, None, vec![name]);
    };
    // The entry is made with the format at its place 0, then opened like a Log Space from before.
    let label = crate::space::numbered(&crate::space::space_name(std::slice::from_ref(&path)), &w.names_taken());
    let new = w.next_id.get_untracked();
    w.next_id.set(new + 1);
    let mut e = crate::saved::SpaceEntry::new(new, label, crate::saved::SpaceKind::Static, crate::saved::ViewState::for_new(w));
    e.sources = vec![crate::saved::SourceSpec::of_path(&path)];
    e.names = vec![name];
    e.file_formats.insert(0, choice);
    crate::hl_ui::mark_fresh(new);
    w.spaces.update(|v| v.push(e));
    crate::saved::schedule_save(w);
    w.open_entry(new, None);
}

/// Files of the open spaces that a save of `d` reads again: those that use it now, or would by its globs.
fn files_to_read(w: Ws, d: &Draft) -> Vec<u64> {
    let lib = formats::library();
    let globs = formats::globs_of(&d.globs);
    w.loaded().iter().filter(|s| s.space.files.iter().any(|f| file_uses(&lib, &globs, d, &s.space, &f.path))).map(|s| s.id).collect()
}

/// Whether the file at `path` of `space` reads with `d`: in a Log Space of
/// several files, when the Log Space's format is `d` (its own format, and
/// its globs, do not count there: ADR-0022); else when its own is, or
/// would be by `d`'s globs.
fn file_uses(lib: &[LogFormat], globs: &[String], d: &Draft, space: &Space, path: &Path) -> bool {
    if space.is_merged() {
        return !d.id.is_empty() && space.reading.format.as_ref().is_some_and(|f| f.id == d.id);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    (!d.id.is_empty() && formats::format_for(lib, path).is_some_and(|f| f.id == d.id)) || globs.iter().any(|g| glob_matches(g, &name))
}

fn count_files(w: Ws, d: &Draft) -> usize {
    let lib = formats::library();
    let globs = formats::globs_of(&d.globs);
    w.loaded().iter().map(|s| s.space.files.iter().filter(|f| file_uses(&lib, &globs, d, &s.space, &f.path)).count()).sum()
}

/// Save: keeps the format and reads again the Log Spaces that use it. `false` when it cannot be saved.
pub fn save(w: Ws, page: &str) -> bool {
    let Some(d) = draft(w, page) else { return false };
    if compile_template(&d.template).is_err() {
        return false;
    }
    let name = d.name.trim().to_string();
    if name.is_empty() {
        w.fmt.note.set("Give the format a name".into());
        return false;
    }
    if formats::library().iter().any(|f| f.id != d.id && f.name.eq_ignore_ascii_case(&name)) {
        w.fmt.note.set(format!("“{name}” is already a Log Format — pick another name"));
        return false;
    }
    w.fmt.note.set(String::new());
    let before = files_to_read(w, &d);
    let files = count_files(w, &d);
    let id = match formats::save(LogFormat { id: d.id.clone(), name: name.clone(), template: d.template.clone(), globs: formats::globs_of(&d.globs), telemetry: formats::library().into_iter().find(|f| f.id == d.id).and_then(|f| f.telemetry) }) {
        Ok(id) => id,
        Err(e) => {
            w.say(format!("Could not save {name}: {e}"));
            return false;
        }
    };
    let saved = Draft { id, name: name.clone(), saved: (name.clone(), d.globs.clone(), d.template.clone()), ..d.clone() };
    let mut again = before;
    for s in files_to_read(w, &saved) {
        if !again.contains(&s) {
            again.push(s);
        }
    }
    // A new name renames the tab.
    let renamed = Draft { page: name.clone(), ..saved };
    w.fmt.drafts.update(|v| {
        if let Some(x) = v.iter_mut().find(|x| x.page == page) {
            *x = renamed.clone();
        }
    });
    if page != name {
        let (old, new) = (Page::LogFormat(page.to_string()), Page::LogFormat(name.clone()));
        w.pages.update(|v| {
            for p in v.iter_mut() {
                if *p == old {
                    *p = new.clone();
                }
            }
        });
        if w.page.with(|p| p.as_ref() == Some(&old)) {
            w.page.set(Some(new));
        }
    }
    w.fmt.lib.update(|n| *n += 1);
    // Read the spaces again with the format; the editor stays in front.
    for id in &again {
        if let Some(sp) = w.loaded_space(*id) {
            reread(w, sp);
        }
    }
    w.say(match files {
        0 => format!("Saved {name}"),
        1 => format!("Saved {name} · reading 1 file again"),
        n => format!("Saved {name} · reading {n} files again"),
    });
    true
}

/// Opens `sp` again from its files (in the background, keeping their names)
/// and puts it in place of the old one; a file shown alone stays shown alone.
fn reread(w: Ws, sp: SharedSpace) {
    let paths: Vec<std::path::PathBuf> = sp.space.files.iter().map(|f| f.path.clone()).collect();
    let names: Vec<String> = sp.space.files.iter().map(|f| f.name.clone()).collect();
    let (name, id) = (sp.space.name.clone(), sp.id);
    let kept = sp.space.reading.kept.clone();
    let part = w.file.with(|f| f.as_ref().filter(|f| f.id == id).and_then(|f| f.part));
    w.root.run(|| {
        spawn(async move {
            let Ok(Ok((new, alone))) = blocking(move || {
                Space::open_named(name, &paths, &names, kept, RULER_BUCKETS, CONTENTS_LABELS).map(|s| {
                    let alone = part.and_then(|i| s.alone(i));
                    (s, alone)
                })
            })
            .await
            else {
                return;
            };
            let shared = SharedSpace { id, space: Arc::new(new), part: None };
            // Only if it is still read (a tab still shows it).
            if w.loaded_space_untracked(id).is_none() {
                return;
            }
            w.put_loaded(id, crate::saved::SpaceKind::Static, shared.space.clone());
            if w.file.with(|f| f.as_ref().is_some_and(|f| f.id == id)) {
                let shown = match (part, alone) {
                    (Some(i), Some(a)) => SharedSpace { id, space: a, part: Some(i) },
                    _ => shared,
                };
                w.stats.set(Some(shown.space.stats.clone()));
                w.file.set(Some(shown));
            }
        })
    });
}

fn revert(w: Ws, page: &str) {
    edit(w, page, |d| {
        d.name = d.saved.0.clone();
        d.globs = d.saved.1.clone();
        d.template = if d.saved.2.is_empty() { d.template.clone() } else { d.saved.2.clone() };
    });
}

fn close_now(w: Ws, page: &str) {
    w.fmt.ask.set(None);
    w.fmt.drafts.update(|v| v.retain(|d| d.page != page));
    w.close_page(&Page::LogFormat(page.to_string()));
}

// ----- the page ---------------------------------------------------------------


/// What each Format Token reads, and an example.
fn token_help(t: &str) -> (&'static str, &'static str) {
    match t {
        "TIMESTAMP" => ("A date and time", "2026-12-07 10:05:12.481"),
        "LEVEL" => ("A log level, word or letter", "INFO, WARN, E"),
        "WORD" => ("Letters, digits and _", "checkout"),
        "NOTSPACE" => ("Anything up to the next space", "c.s.api.CheckoutController"),
        "INT" => ("A whole number", "4121"),
        "NUMBER" => ("A number, with or without decimals", "4121, 0.25"),
        "IP" => ("An IPv4 or IPv6 address", "10.20.8.4"),
        "UUID" => ("A UUID", "3f2c…-9e1a"),
        "HEX" => ("A hex number", "0x7f3a, e3b0c442"),
        "QUOTED" => ("Text in double quotes, quotes included", "\"GET /health HTTP/1.1\""),
        "DATA" => ("Anything, as little as fits", "nio-8080-exec-3"),
        "GREEDY" => ("Everything to the end of the line", "the rest of the line"),
        _ => ("", ""),
    }
}

/// Lines to preview when no open file uses the format.
const SAMPLE: [&str; 6] = [
    "2026-12-07 10:05:12.481  INFO 4121 --- [nio-8080-exec-3] c.s.api.CheckoutController : POST /checkout user=alice took 182ms",
    "2026-12-07 10:05:12.733  WARN 4121 --- [pool-2-thread-1] c.s.pay.GatewayClient : retry 1/3 for order 88231",
    "2026-12-07 10:05:13.002 ERROR 4121 --- [pool-2-thread-1] c.s.pay.GatewayClient : timeout after 5000ms calling payment-gw",
    "\tat c.s.pay.GatewayClient.call(GatewayClient.java:88)",
    "GET /health 200 3ms",
    "2026-12-07 10:05:14.120 DEBUG 4121 --- [main] c.s.api.HealthCheck : ok",
];

/// The open files the format reads, the shown space's first: (label, path).
fn preview_files(w: Ws, d: &Draft) -> Vec<(String, std::path::PathBuf)> {
    let lib = formats::library();
    let globs = formats::globs_of(&d.globs);
    let shown = w.file.with(|f| f.as_ref().map(|f| f.id));
    let mut spaces = w.loaded();
    spaces.sort_by_key(|s| Some(s.id) != shown);
    let mut out = Vec::new();
    for s in &spaces {
        for f in &s.space.files {
            if file_uses(&lib, &globs, d, &s.space, &f.path) && !out.iter().any(|(_, p)| p == &f.path) {
                out.push((format!("{} › {}", s.space.name, f.name), f.path.clone()));
            }
        }
    }
    out
}

/// The first 20 lines of `path` (each cut to 400 characters), kept per path:
/// the preview runs again at every template keystroke and must not open the
/// file on the UI thread each time. One `metadata` call tells if it changed;
/// a file that already had its 20 lines only grows at the end, so it is read
/// again only when it got shorter.
fn head_lines(path: &Path) -> Option<Vec<String>> {
    thread_local! {
        static HEADS: std::cell::RefCell<std::collections::HashMap<std::path::PathBuf, (u64, Vec<String>)>> = Default::default();
    }
    const HEAD: usize = 20;
    let len = std::fs::metadata(path).ok()?.len();
    let hit = HEADS.with(|h| h.borrow().get(path).filter(|(l, lines)| *l == len || (lines.len() >= HEAD && len >= *l)).map(|(_, lines)| lines.clone()));
    if hit.is_some() {
        return hit;
    }
    let file = std::fs::File::open(path).ok()?;
    let lines: Vec<String> = std::io::BufReader::new(file).lines().take(HEAD).map_while(Result::ok).map(|l| l.chars().take(400).collect()).collect();
    HEADS.with(|h| {
        let mut h = h.borrow_mut();
        // A handful of files at most are previewed in a session; this only stops it from growing.
        if h.len() >= 64 {
            h.clear();
        }
        h.insert(path.to_path_buf(), (len, lines.clone()));
    });
    Some(lines)
}

/// Where the preview's lines come from, and the lines: the first 20 of the
/// file picked, else of an open file the format reads (`files`).
fn sample(w: Ws, d: &Draft, mut files: Vec<(String, std::path::PathBuf)>) -> (String, Vec<String>) {
    if let Some(p) = w.fmt.preview.with(|v| v.iter().find(|(pg, _)| *pg == d.page).map(|(_, p)| p.clone())) {
        match files.iter().position(|(_, x)| *x == p) {
            Some(i) => {
                let picked = files.remove(i);
                files.insert(0, picked);
            }
            // A file of a Log Space of several files, whose own format this is: its own lines (ADR-0022).
            None => {
                let label = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                files.insert(0, (label, p));
            }
        }
    }
    for (label, path) in &files {
        if let Some(lines) = head_lines(path) {
            return (label.clone(), lines);
        }
    }
    ("sample lines (no open file uses it)".to_string(), SAMPLE.iter().map(|s| s.to_string()).collect())
}

/// The token of each field of `template`: `%{TOKEN:field}`, or "regex" for a named group.
fn field_tokens(template: &str, fields: &[String]) -> Vec<String> {
    fields
        .iter()
        .map(|f| {
            let needle = format!(":{f}}}");
            match template.find(&needle).and_then(|end| template[..end].rfind("%{").map(|s| &template[s + 2..end])) {
                Some(tok) => format!("%{{{tok}}}"),
                None => "regex".to_string(),
            }
        })
        .collect()
}

pub fn format_page(w: Ws, page: String) -> View {
    let p = page.clone();
    // Read once: the page is built again only when another tab shows.
    let d0 = untracked(|| draft(w, &page));
    let Some(d0) = d0 else {
        return view().flex_1().p(px(sp::SECTION)).bg(rgb(pal::BG.get())).test_id("page").child(ui(format!("No Log Format named {page}.")).text_color(rgb(pal::MUTED.get())));
    };
    let get = {
        let p = p.clone();
        move || draft(w, &p).unwrap_or_else(|| d0.clone())
    };
    let crumb = |t: &'static str, id: &'static str| {
        view().cursor_pointer().test_id(id).on_press(move || crate::settings::open(w, SetPage::Formats)).child(ui(t).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())))
    };
    let g1 = get.clone();
    let g2 = get.clone();
    // A memo: how many open files use the format changes rarely, while
    // `w.spaces` is written by every Live batch.
    let used_n = computed({
        let g = get.clone();
        move || count_files(w, &g())
    });
    let (pr, ps) = (p.clone(), p.clone());
    let top = view()
        .h(px(TOP_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .pl(px(sp::XL2))
        .pr(px(sp::LG))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .child(crumb("Settings", "crumb-settings"))
        .child(ui("›").text_color(rgb(pal::GHOST.get())))
        .child(crumb("Log Formats", "crumb-formats"))
        .child(ui("›").text_color(rgb(pal::GHOST.get())))
        .child(ui(move || SharedString::from(g1().name)).text_size(px(font::MONO)))
        .child(spacer())
        .child(dynamic(move || {
            let d = g2();
            let n = used_n.get();
            let (t, c) = if compile_template(&d.template).is_err() {
                ("Fix the template to save".to_string(), pal::ERROR.get())
            } else if d.dirty() {
                ("Preview only — the open files still use the saved template".to_string(), pal::WARN_TEXT.get())
            } else {
                (format!("Saved · used by {}", plural(n, "open file")), pal::OK_TEXT.get())
            };
            let note = w.fmt.note.get();
            let mut v = view().flex_row().items_center().gap(px(sp::SM));
            if !note.is_empty() {
                v = v.child(ui(note).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())).test_id("format-note"));
            }
            let ok = compile_template(&d.template).is_ok() && d.dirty();
            let label = if !d.dirty() {
                "Saved".to_string()
            } else if n == 0 {
                "Save".to_string()
            } else {
                format!("Save · re-reads {}", plural(n, "file"))
            };
            let (pr, ps) = (pr.clone(), ps.clone());
            v.child(view().w(px(STATE_W)).flex_row().justify_end().test_id("format-state-slot").child(ui(t).truncate().text_size(px(font::MONO)).text_color(rgb(c)).test_id("format-state")))
                .child(
                    view()
                        .h(px(size::BTN))
                        .px(px(sp::LG))
                        .rounded(px(radius::MD))
                        .justify_center()
                        .border_1()
                        .border_color(rgb(pal::LINE.get()))
                        .opacity(if d.dirty() { 1.0 } else { alpha::MUTED })
                        .cursor_pointer()
                        .test_id("format-revert")
                        .on_press(move || revert(w, &pr))
                        .child(ui("Revert").text_size(px(font::MONO)).text_color(rgb(pal::FG2.get()))),
                )
                .child(
                    view()
                        .h(px(size::BTN))
                        .min_w(px(SAVE_MIN_W))
                        .px(px(sp::LG))
                        .rounded(px(radius::MD))
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .bg(rgb(if ok { pal::ACCENT.get() } else { pal::ACCENT_OFF.get() }))
                        .cursor_pointer()
                        .test_id("format-save")
                        .on_press(move || {
                            if ok {
                                save(w, &ps);
                            }
                        })
                        .child(ui(label).text_size(px(font::MONO)).text_color(rgb(pal::BG.get())).font_weight(weight::medium())),
                )
        }));

    let pa = p.clone();
    let ask = dynamic(move || {
        if w.fmt.ask.get().as_deref() != Some(pa.as_str()) {
            return view();
        }
        let d = draft(w, &pa);
        let can = d.as_ref().is_some_and(|d| compile_template(&d.template).is_ok());
        let n = d.as_ref().map_or(0, |d| count_files(w, d));
        let name = d.map(|d| d.name).unwrap_or_default();
        let reads = match n {
            0 => String::new(),
            1 => " Saving re-reads 1 open file.".to_string(),
            n => format!(" Saving re-reads {n} open files."),
        };
        let btn = |t: &'static str, id: &'static str, fg: u32, bg: u32| {
            view().h(px(size::BTN)).px(px(sp::LG)).rounded(px(radius::MD)).justify_center().border_1().border_color(rgb(pal::LINE.get())).bg(rgb(bg)).cursor_pointer().test_id(id).child(ui(t).text_size(px(font::MONO)).text_color(rgb(fg)))
        };
        let (pc, pd, ps) = (pa.clone(), pa.clone(), pa.clone());
        view()
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(sp::LG))
            .px(px(sp::XL2))
            .py(px(sp::MD))
            .bg(rgb(pal::WARN_SOFT.get()))
            .border_b(px(1.0))
            .border_color(rgb(pal::WARN_EDGE.get()))
            .label("Unsaved changes")
            .test_id("format-ask")
            .child(ui(format!("{name} has changes that are not saved.{reads}")).text_color(rgb(pal::WARN_INK.get())))
            .child(spacer())
            .child(btn("Cancel", "ask-cancel", pal::FG2.get(), pal::BG.get()).on_press(move || {
                let _ = &pc;
                w.fmt.ask.set(None)
            }))
            .child(btn("Discard", "ask-discard", pal::ERROR.get(), pal::BG.get()).on_press(move || close_now(w, &pd)))
            .child(btn("Save", "ask-save", pal::BG.get(), if can { pal::ACCENT.get() } else { pal::ACCENT_OFF.get() }).on_press(move || {
                if can && save(w, &ps) {
                    let name = draft(w, &ps).map(|d| d.page).unwrap_or(ps.clone());
                    close_now(w, &name);
                }
            }))
    });

    // The unsaved-changes bar lies over the editor's top, out of the flow:
    // the editor does not move as it comes and goes (ticket 22).
    let below_top = view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .child(origin_note(w, p.clone()))
        .child(view().flex_1().min_h(px(0.0)).flex_row().child(scroll().flex_1().min_w(px(0.0)).child(main(w, p.clone(), get.clone()))).child(aside(w, p)))
        .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).child(ask));
    view()
        .flex_1()
        .min_h(px(0.0))
        .bg(rgb(pal::BG.get()))
        .test_id("page")
        .child(top)
        .child(below_top)
}

/// A line at the top of the editor saying which Log Space reads with it
/// (ADR-0022): opened from a file row of a Log Space of several files, the
/// format is the file's own, used when it is opened on its own; opened for
/// such a Log Space, it reads all its files, and another can be picked.
fn origin_note(w: Ws, page: String) -> View {
    view().flex_none().child(dynamic(move || {
        let link = |t: String, id: &'static str, go: Box<dyn Fn()>| {
            view().cursor_pointer().test_id(id).on_press(move || go()).child(ui(t).text_size(px(font::MONO)).text_color(rgb(pal::ACCENT.get())))
        };
        let (text, action) = match origin_of(w, &page) {
            Some(Origin::Space(id)) if merged_space(w, id).is_some() => {
                let name = w.name_of(id).unwrap_or_default();
                (format!("{name} reads all its files with this Log Format."), link("Use another…".into(), "format-use-another", Box::new(move || choose_space_format(w, id))))
            }
            // While a file is Shown Alone: it is this file that reads with the format (ADR-0029).
            Some(Origin::File(id, i)) if merged_space(w, id).is_some() => {
                let space = w.name_of(id).unwrap_or_default();
                let file = file_refs(w, id).into_iter().nth(i).map(|f| f.name).unwrap_or_default();
                (format!("{file} reads alone with this Log Format in {space}."), link("Use another…".into(), "format-use-another", Box::new(move || choose_source_format(w, id, i))))
            }
            _ => return view(),
        };
        view()
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(sp::LG))
            .px(px(sp::XL2))
            .py(px(sp::SM))
            .bg(rgb(pal::ACCENT_SOFT.get()))
            .border_b(px(1.0))
            .border_color(rgb(pal::LINE_SOFT.get()))
            .test_id("format-origin")
            .child(ui(text).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get())).test_id("format-origin-text"))
            .child(action)
    }))
}

fn label_input(label: &'static str, field: nsh_core::element::Input) -> View {
    view().gap(px(sp::XS)).child(ui(label).text_size(px(font::SM)).text_color(rgb(pal::HINT.get()))).child(field)
}

fn field_box() -> nsh_core::element::Input {
    input().h(px(CTRL_H)).px(px(sp::MD)).rounded(px(radius::MD)).border_1().border_color(rgb(pal::LINE.get())).text_size(px(font::MD))
}

fn main(w: Ws, page: String, get: impl Fn() -> Draft + Clone + 'static) -> View {
    let (pn, pg, pt) = (page.clone(), page.clone(), page.clone());
    let (g1, g2, g3, g4, g5, g6) = (get.clone(), get.clone(), get.clone(), get.clone(), get.clone(), get.clone());
    // The open files the format reads, as a memo: `w.spaces` and `w.file` are
    // written by every Live batch, the list changes rarely, so the preview below
    // does not run again (nor reads a file) for a batch that leaves it alone.
    let files_now = computed({
        let g = get.clone();
        move || preview_files(w, &g())
    });
    // A memo, so a Live batch that does not change who uses the format leaves "Used by" alone.
    let users_now = computed(move || {
        let d = g6();
        w.fmt.lib.get();
        let spaces = w.loaded();
        if d.id.is_empty() { Vec::new() } else { users(&spaces, &d.id) }
    });
    view()
        .w_full()
        .max_w(px(MAIN_MAX_W))
        .px(px(MAIN_PX))
        .pt(px(BLOCK_GAP))
        .pb(px(MAIN_PB))
        .child(
            view()
                .flex_row()
                .gap(px(sp::XL2))
                .items_end()
                .child(label_input("Name", field_box().w(px(NAME_W)).font_family(SANS).label("Name").value(move || g1().name).on_change(move |t: &str| edit(w, &pn, |d| d.name = t.to_string())).test_id("format-name")).w(px(NAME_W)))
                .child(
                    label_input(
                        "Applies on its own to files named",
                        field_box().font_family(MONO).label("File names").placeholder("app*.log, access*.log").value(move || g2().globs).on_change(move |t: &str| edit(w, &pg, |d| d.globs = t.to_string())).test_id("format-globs"),
                    )
                    .flex_1(),
                )
                .child(view().gap(px(sp::XS)).child(ui("Used by").text_size(px(font::SM)).text_color(rgb(pal::HINT.get()))).child(dynamic(move || {
                    let u = users_now.get();
                    let mut v = view().h(px(CTRL_H)).flex_row().items_center().gap(px(sp::SM));
                    if u.is_empty() {
                        return v.child(ui("no open file").text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())));
                    }
                    let files: usize = u.iter().map(|x| x.1).sum();
                    for (name, _) in u {
                        v = v.child(view().px(px(sp::MD)).py(px(sp::XXS)).rounded(px(radius::MD)).bg(rgb(pal::OK_SOFT.get())).child(ui(name).text_size(px(font::MONO)).text_color(rgb(pal::OK_TEXT.get()))));
                    }
                    v.child(ui(format!("{} open", plural(files, "file"))).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())))
                }))),
        )
        .child(cap("Template").mt(px(BLOCK_GAP)).mb(px(sp::SM)))
        .child(
            input()
                .h(px(CTRL_H))
                .px(px(sp::LG))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(move || rgb(if compile_template(&g3().template).is_err() { pal::ERROR_EDGE.get() } else { pal::ACCENT_BORDER.get() }))
                .font_family(MONO)
                .text_size(px(font::LG))
                .label("Template")
                .value(move || g4().template)
                .on_change(move |t: &str| edit(w, &pt, |d| d.template = t.to_string()))
                .test_id("format-template"),
        )
        .child(dynamic(move || template_line(&g5().template)))
        .child(
            ui("Write %{TOKEN:field} for each part; everything else is matched as written, and a space matches one or more spaces. Fields named timestamp, level, module and message fill the fixed columns; any other field becomes a column of its own.")
                .whitespace_normal()
                .mt(px(sp::SM))
                .text_size(px(font::SM))
                .text_color(rgb(pal::FAINT.get())),
        )
        .child(dynamic(move || fields_and_preview(w, &get(), files_now.get())))
}

/// The template again under its field, each field in its color, the wrong
/// part red and the reason under it. Both are one line, the reason's kept
/// while there is none, so nothing below moves as the user types (ticket 22).
fn template_line(t: &str) -> View {
    let mut line = mono("").text_size(px(font::MONO)).text_color(rgb(pal::MUTED.get())).truncate();
    let (err_span, err) = match compile_template(t) {
        Ok(_) => (None, None),
        Err(e) => (Some(e.span.clone()), Some(e.message)),
    };
    let mut i = 0;
    let mut field = 0usize;
    while i < t.len() {
        let rest = &t[i..];
        let end = if rest.starts_with("%{") { rest.find('}').map_or(t.len(), |c| i + c + 1) } else { rest.find("%{").map_or(t.len(), |c| i + c) };
        let end = end.max(i + rest.chars().next().map_or(1, char::len_utf8));
        let piece = &t[i..end];
        let bad = err_span.as_ref().is_some_and(|s| s.start < end && (s.end > i || (s.start == s.end && s.start >= i && s.start < end)));
        let mut span = text(SharedString::from(piece.to_string()));
        if bad {
            span = span.text_color(rgb(pal::ERROR.get())).underline().text_decoration_wavy().text_decoration_color(rgb(pal::ERROR.get()));
        } else if piece.starts_with("%{") && piece.contains(':') {
            span = span.text_color(rgb(pal::FIELD_FG[field % pal::FIELD_FG.len()].get())).font_weight(weight::semibold());
            field += 1;
        } else if piece.starts_with("%{") {
            span = span.text_color(rgb(pal::FG2.get()));
        }
        line = line.child(span);
        i = end;
    }
    let reason = match err {
        Some(e) => ui(e).text_color(rgb(pal::ERROR.get())).test_id("format-error"),
        None => ui(" "),
    };
    view().mt(px(sp::SM)).test_id("format-echo").child(line).child(view().mt(px(sp::SM)).child(reason.truncate().text_size(px(font::MONO))))
}

fn fields_and_preview(w: Ws, d: &Draft, files: Vec<(String, std::path::PathBuf)>) -> View {
    let cur = compile_template(&d.template);
    let stale = cur.is_err();
    let used: Option<CompiledFormat> = cur.ok().or_else(|| compile_template(&d.good).ok());
    let (source, lines) = sample(w, d, files.clone());
    // A line that starts with whitespace, after the first, goes with the line above.
    let cont = |i: usize, l: &str| i > 0 && l.starts_with(|c: char| c.is_whitespace());
    let parents: Vec<(usize, &str)> = lines.iter().enumerate().filter(|(i, l)| !cont(*i, l)).map(|(i, l)| (i, l.as_str())).collect();
    let mut out = view();
    let Some(c) = used else {
        return out.child(ui("The preview starts once the template can be read.").mt(px(BLOCK_GAP)).text_color(rgb(pal::FAINT.get())));
    };
    let preview = preview_format(&c, &parents, parents.iter().map(|(i, l)| (*i, *l)));
    // Fields: name, token, the column it fills, and how many lines it was read on.
    let toks = field_tokens(if stale { &d.good } else { &d.template }, &c.fields);
    let total = parents.len();
    out = out.child(cap("Fields").mt(px(BLOCK_GAP)).mb(px(sp::SM)).test_id("format-fields-cap"));
    let head = |t: &'static str| ui(t).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()));
    out = out.child(
        view()
            .flex_row()
            .py(px(sp::XS))
            .border_b(px(1.0))
            .border_color(rgb(pal::LINE_SOFT.get()))
            .child(head("Field").w(px(FIELD_COL_W)))
            .child(head("Token").w(px(FIELD_COL_W)))
            .child(head("Column").flex_1())
            .child(head("Read on").w(px(READ_ON_W))),
    );
    for (fi, f) in c.fields.iter().enumerate() {
        let hits = preview.lines.iter().filter(|l| l.fields.iter().any(|(r, k)| *k == fi && r.start < r.end)).count();
        let fixed = FIXED_FIELDS.contains(&f.as_str());
        let col = if fixed { format!("{} (fixed column)", f.to_uppercase()) } else { format!("New column “{f}”") };
        let cov_c = if hits == total { pal::OK_TEXT.get() } else if hits > 0 { pal::WARN_TEXT.get() } else { pal::ERROR.get() };
        out = out.child(
            view()
                .flex_row()
                .items_center()
                .py(px(sp::SM))
                .border_b(px(1.0))
                .border_color(rgb(pal::LINE_FAINT.get()))
                .test_id(&format!("format-field-{f}"))
                .child(view().w(px(FIELD_COL_W)).flex_row().items_center().gap(px(sp::SM)).child(view().w(px(SWATCH)).h(px(SWATCH)).rounded(px(radius::SM)).bg(rgb(pal::FIELD_BG[fi % pal::FIELD_BG.len()].get()))).child(mono(f.clone())))
                .child(mono(toks[fi].clone()).w(px(FIELD_COL_W)).text_color(rgb(pal::MUTED.get())))
                .child(ui(col).flex_1().text_color(rgb(if fixed { pal::FG2.get() } else { pal::ACCENT_TEXT.get() })))
                .child(mono(format!("{hits} of {total} lines")).w(px(READ_ON_W)).text_right().text_color(rgb(cov_c))),
        );
    }
    // Preview: each line with its fields in their colors; a line not matched says so.
    let summary = preview.summary();
    let all = preview.matched() == total;
    // A stale preview says so in this heading row, not on a line of its own
    // that would push the preview down (ticket 22).
    let mut said = view().flex_1().min_w(px(0.0)).flex_row().items_center().gap(px(sp::LG)).child(ui(format!("· first {} lines", lines.len())).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())).flex_none());
    if stale {
        said = said.child(ui("Showing last valid pattern — the preview updates again once the template is fixed.").truncate().min_w(px(0.0)).text_size(px(font::MONO)).text_color(rgb(pal::WARN_TEXT.get())).test_id("format-stale"));
    }
    out = out.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(sp::LG))
            .mt(px(BLOCK_GAP))
            .mb(px(sp::SM))
            .child(cap("Preview"))
            .child(ui("sample from").text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())))
            .child(preview_pick(w, d, source, files))
            .child(said)
            .child(ui(summary).text_size(px(font::MONO)).text_color(rgb(if all { pal::OK_TEXT.get() } else { pal::WARN_TEXT.get() })).test_id("format-count")),
    );
    let mut box_ = view().rounded(px(radius::MD)).border_1().border_color(rgb(pal::LINE_SOFT.get())).overflow_hidden().opacity(if stale { alpha::DISABLED } else { 1.0 }).test_id("format-preview");
    let mut pi = 0usize;
    for (i, l) in lines.iter().enumerate() {
        let (body, note, note_c, bg) = if cont(i, l) {
            (mono(l.clone()).text_color(rgb(pal::FG.get())), "goes with the line above", pal::FAINT.get(), pal::BG.get())
        } else {
            let pl = &preview.lines[pi];
            pi += 1;
            if pl.matched {
                let mut t = mono("").text_color(rgb(pal::FG.get()));
                let mut at = 0;
                for (r, k) in &pl.fields {
                    if r.start < at {
                        continue;
                    }
                    if r.start > at {
                        t = t.child(SharedString::from(l[at..r.start].to_string()));
                    }
                    t = t.child(text(SharedString::from(l[r.clone()].to_string())).text_color(rgb(pal::FIELD_FG[k % pal::FIELD_FG.len()].get())));
                    at = r.end;
                }
                if at < l.len() {
                    t = t.child(SharedString::from(l[at..].to_string()));
                }
                (t, "", pal::FAINT.get(), pal::BG.get())
            } else {
                (mono(l.clone()).text_color(rgb(pal::FG.get())), "not matched — stays in MESSAGE", pal::WARN_TEXT.get(), pal::WARN_SOFT.get())
            }
        };
        box_ = box_.child(
            view()
                .flex_row()
                .items_start()
                .gap(px(sp::LG))
                .px(px(sp::LG))
                .py(px(sp::XS))
                .border_t(px(1.0))
                .border_color(rgb(pal::LINE_FAINT.get()))
                .bg(rgb(bg))
                .child(mono(format!("{}", i + 1)).w(px(LINE_NO_W)).text_right().text_size(px(font::CAP)).text_color(rgb(pal::GHOST.get())))
                .child(view().flex_1().min_w(px(0.0)).child(body.text_size(px(font::MONO)).whitespace_normal()))
                .child(ui(note).text_size(px(font::CAP)).text_color(rgb(note_c))),
        );
    }
    out.child(box_).child(
        ui("A line the template does not match is read by Auto-detect; continuation lines go with the line above. Saving re-reads the open files that use the format.")
            .whitespace_normal()
            .mt(px(sp::SM))
            .text_size(px(font::SM))
            .text_color(rgb(pal::FAINT.get())),
    )
}

/// "sample from api-prod › app.log ▾": another open file this Log Format reads.
fn preview_pick(w: Ws, d: &Draft, source: String, files: Vec<(String, std::path::PathBuf)>) -> View {
    let page = d.page.clone();
    let mut v = view().flex_row().items_center().gap(px(sp::XS)).px(px(sp::XS)).rounded(px(radius::MD)).test_id("format-preview-pick").child(mono(source).text_size(px(font::SM)).text_color(rgb(pal::FG2.get())));
    if files.len() > 1 {
        v = v.cursor_pointer().hover_bg().label("Pick another open file this Log Format reads").child(ui("▾").text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get()))).on_press(move || {
            let items: Vec<nsh_core::element::desktop::MenuItem> = files
                .iter()
                .map(|(label, path)| {
                    let (page, path) = (page.clone(), path.clone());
                    nsh_core::element::desktop::MenuItem::new(label.clone()).on_select(move || {
                        w.fmt.preview.update(|v| {
                            v.retain(|(p, _)| *p != page);
                            v.push((page.clone(), path.clone()));
                        });
                    })
                })
                .collect();
            let _ = nsh_core::element::desktop::popup_menu(items);
        });
    }
    v
}

/// The Format Tokens whose name or help has `q` (any case).
pub fn tokens_matching(q: &str) -> Vec<&'static str> {
    let q = q.trim().to_lowercase();
    TOKENS.iter().map(|(t, _)| *t).filter(|t| {
        let (d, ex) = token_help(t);
        q.is_empty() || format!("{t} {d} {ex}").to_lowercase().contains(&q)
    }).collect()
}

/// "+ Custom token (name + regex)…": a named group `(?<name>regex)` at the end of the template.
fn custom_token(w: Ws, page: String) -> View {
    let c = w.fmt.custom;
    let form = move || {
        let page = page.clone();
        let field = |placeholder: &'static str, id: &'static str, get: fn(&(String, String)) -> String, set: fn(&mut (String, String), String)| {
            input()
                .h(px(size::BTN))
                .px(px(sp::SM))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .bg(rgb(pal::BG.get()))
                .font_family(MONO)
                .text_size(px(font::SM))
                .placeholder(placeholder)
                .value(move || c.with(|v| v.as_ref().map(get).unwrap_or_default()))
                .on_change(move |t: &str| c.update(|v| if let Some(v) = v { set(v, t.to_string()) }))
                .test_id(id)
        };
        let add = move || {
            let Some((name, re)) = c.get_untracked() else { return };
            let (name, re) = (name.trim().to_string(), re.trim().to_string());
            if name.is_empty() || re.is_empty() || !name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
                w.say("A custom token needs a name (letters, digits, _) and a regex".into());
                return;
            }
            edit(w, &page, |d| d.template = format!("{} (?<{name}>{re})", d.template.trim_end()));
            c.set(None);
        };
        view()
            .gap(px(sp::SM))
            .mb(px(sp::SM))
            .child(field("name", "custom-token-name", |v| v.0.clone(), |v, t| v.0 = t))
            .child(field("regex, such as [A-Z]{3}-\\d+", "custom-token-regex", |v| v.1.clone(), |v, t| v.1 = t))
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::SM))
                    .child(view().px(px(sp::MD)).py(px(sp::TINY)).rounded(px(radius::MD)).bg(rgb(pal::ACCENT.get())).cursor_pointer().test_id("custom-token-add").on_press(add).child(ui("Add").text_size(px(font::MONO)).text_color(rgb(pal::BG.get()))))
                    .child(view().px(px(sp::MD)).py(px(sp::TINY)).rounded(px(radius::MD)).border_1().border_color(rgb(pal::LINE.get())).cursor_pointer().on_press(move || c.set(None)).child(ui("Cancel").text_size(px(font::MONO)))),
            )
    };
    // The form opens above the link: the box grows upward from the window's
    // bottom, so the link and its note stay where they are (ticket 22).
    view()
        .px(px(sp::XL))
        .py(px(sp::LG))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .child(when(move || c.get().is_some(), form))
        .child(
            view()
                .cursor_pointer()
                .test_id("custom-token")
                .on_press(move || c.set(if c.get_untracked().is_some() { None } else { Some(Default::default()) }))
                .child(ui("+ Custom token (name + regex)…").text_size(px(font::MONO)).text_color(rgb(pal::ACCENT.get()))),
        )
        .child(ui("Regex lives only here, to say which stretch of a line a field takes.").whitespace_normal().mt(px(sp::TINY)).text_size(px(font::CAP)).text_color(rgb(pal::HINT.get())))
}

/// The right side: templates to start from, then the Format Tokens (a click adds one at the end).
fn aside(w: Ws, page: String) -> View {
    let mut starts = view().px(px(sp::XL)).pt(px(sp::XL)).pb(px(sp::LG)).border_b(px(1.0)).border_color(rgb(pal::LINE_SOFT.get())).child(cap("Start from").mb(px(sp::SM)));
    for (i, (name, t, _)) in log_core::log_format::BUILT_IN.iter().enumerate() {
        let p = page.clone();
        starts = starts.child(
            pressable()
                .px(px(sp::MD))
                .py(px(sp::XS))
                .rounded(px(radius::MD))
                .test_id(&format!("format-start-{i}"))
                .on_press(move || edit(w, &p, |d| d.template = t.to_string()))
                .child(ui(*name).text_color(rgb(pal::FG.get())))
                .child(mono(*t).truncate().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))),
        );
    }
    let p2 = page.clone();
    let toks = dynamic(move || {
    let page = p2.clone();
    let mut toks = view().px(px(sp::SM)).pb(px(sp::MD));
    let found = tokens_matching(&w.fmt.tok_q.get());
    if found.is_empty() {
        toks = toks.child(ui("No token has that").px(px(sp::MD)).py(px(sp::SM)).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
    }
    for tok in found {
        let p = page.clone();
        let (d, ex) = token_help(tok);
        toks = toks.child(
            pressable()
                .px(px(sp::MD))
                .py(px(sp::SM))
                .rounded(px(radius::MD))
                .test_id(&format!("token-{tok}"))
                .on_press(move || {
                    edit(w, &p, |d| {
                        // A field name of its own: level, level2, ...
                        let base = tok.to_lowercase();
                        let taken = |n: &str| d.template.contains(&format!(":{n}}}"));
                        let name = if !taken(&base) { base.clone() } else { (2..).map(|i| format!("{base}{i}")).find(|n| !taken(n)).unwrap() };
                        d.template = format!("{} %{{{tok}:{name}}}", d.template.trim_end());
                    })
                })
                .child(mono(tok).font_weight(weight::semibold()).text_color(rgb(pal::ACCENT_TEXT.get())))
                .child(ui(d).text_size(px(font::SM)).text_color(rgb(pal::FG2.get())))
                .child(mono(ex).truncate().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))),
        );
    }
    toks
    });
    let find = input()
        .mt(px(sp::SM))
        .h(px(size::BTN))
        .px(px(sp::SM))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .text_size(px(font::MONO))
        .placeholder("Find a token")
        .value(w.fmt.tok_q)
        .on_change(move |t: &str| w.fmt.tok_q.set(t.to_string()))
        .test_id("token-find");
    view()
        .w(px(ASIDE_W))
        .flex_none()
        .bg(rgb(pal::SUNK.get()))
        .border_l(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .child(starts)
        .child(view().px(px(sp::XL)).pt(px(sp::XL)).pb(px(sp::MD)).child(cap("Format Tokens")).child(find))
        .child(scroll().flex_1().min_h(px(0.0)).child(toks))
        .child(custom_token(w, page))
}
