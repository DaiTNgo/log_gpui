//! The Log Format editor tab: the format's name, the file names it applies
//! to on its own, which open Log Spaces use it; its template, compiled at
//! every keystroke (`log_core::log_format::compile_template`) with each field
//! in its color, or red with the reason when it cannot be read; the fields
//! and the column each fills; a preview over the first 20 lines of an open
//! file that uses it (else sample lines), each field in its color; between
//! them the Telemetry section (what reads the format's lines as telemetry:
//! None, OTLP or an installed Reader Plugin, with the plugin's settings), and
//! the Preview counts the records that reader makes of its lines. Save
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
use log_core::telemetry::{PluginRef, ReaderRef};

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
    /// What reads the format's lines as telemetry, being edited (None: nothing).
    pub reader: Option<ReaderRef>,
    /// The reader as saved.
    pub saved_reader: Option<ReaderRef>,
    /// The format had a Telemetry Mapping (an older version's): the Telemetry
    /// section says it is gone until the format is saved.
    pub mapping_gone: bool,
}

impl Draft {
    pub fn dirty(&self) -> bool {
        (self.name.as_str(), self.globs.as_str(), self.template.as_str()) != (self.saved.0.as_str(), self.saved.1.as_str(), self.saved.2.as_str()) || self.reader != self.saved_reader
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
    /// The tabs (by page) whose Telemetry section is open; it starts folded.
    pub tel_open: Signal<Vec<String>>,
    /// Bumped when a Reader Plugin has read a Preview in the background.
    pub tel_read: Signal<u64>,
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
        FormatState { drafts: signal(Vec::new()), ask: signal(None), lib: signal(0), note: signal(String::new()), preview: signal(Vec::new()), tok_q: signal(String::new()), custom: signal(None), origin: signal(Vec::new()), tel_open: signal(Vec::new()), tel_read: signal(0) }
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
    Draft { page: f.name.clone(), id: f.id.clone(), name: f.name.clone(), globs: globs.clone(), template: f.template.clone(), good: f.template.clone(), saved: (f.name.clone(), globs, f.template.clone()), reader: f.reader.clone(), saved_reader: f.reader.clone(), mapping_gone: f.mapping_gone }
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
        v.push(Draft { page: name.clone(), id: String::new(), name: name.clone(), globs: String::new(), template: template.clone(), good: template, saved: Default::default(), reader: None, saved_reader: None, mapping_gone: false })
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
        Follow::Terminal => crate::live::held::TERMINAL_KEY.to_string(),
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
    let id = match formats::save(LogFormat { id: d.id.clone(), name: name.clone(), template: d.template.clone(), globs: formats::globs_of(&d.globs), reader: saved_reader(&d), mapping_gone: false }) {
        Ok(id) => id,
        Err(e) => {
            w.say(format!("Could not save {name}: {e}"));
            return false;
        }
    };
    let saved = Draft { id, name: name.clone(), saved: (name.clone(), d.globs.clone(), d.template.clone()), saved_reader: d.reader.clone(), mapping_gone: false, ..d.clone() };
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
        d.reader = d.saved_reader.clone();
    });
}

/// The reader Save writes: the draft's; OTLP JSON Lines keeps its built-in reader.
fn saved_reader(d: &Draft) -> Option<ReaderRef> {
    if d.id == formats::OTLP_FORMAT_ID {
        return Some(ReaderRef::Otlp);
    }
    d.reader.clone()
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

/// The first 20 lines of `path` (each cut to [`HEAD_LINE_MAX`] characters: whole, as
/// a reader of telemetry needs them, an OTLP request or a record's Chunks), kept per path:
/// the preview runs again at every template keystroke and must not open the
/// file on the UI thread each time. One `metadata` call tells if it changed;
/// a file that already had its 20 lines only grows at the end, so it is read
/// again only when it got shorter.
/// Longest a Preview line is kept; the rows cut what does not fit on screen.
const HEAD_LINE_MAX: usize = 64 * 1024;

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
    let lines: Vec<String> = std::io::BufReader::new(file).lines().take(HEAD).map_while(Result::ok).map(|l| l.chars().take(HEAD_LINE_MAX).collect()).collect();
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
                        field_box().font_family(crate::kit::mono_family()).label("File names").placeholder("app*.log, access*.log").value(move || g2().globs).on_change(move |t: &str| edit(w, &pg, |d| d.globs = t.to_string())).test_id("format-globs"),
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
                .font_family(crate::kit::mono_family())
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
        .child(dynamic({
            let g = get.clone();
            move || fields_and_preview(w, &g(), files_now.get(), Part::Fields)
        }))
        // Between Fields and Preview (spec log-format-editor, "Bố cục trình soạn").
        .child(telemetry_section(w, page.clone(), get.clone()))
        .child(dynamic(move || fields_and_preview(w, &get(), files_now.get(), Part::Preview)))
}

/// Which half of [`fields_and_preview`] to draw: the Telemetry section lies between them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Fields,
    Preview,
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

fn fields_and_preview(w: Ws, d: &Draft, files: Vec<(String, std::path::PathBuf)>, part: Part) -> View {
    let cur = compile_template(&d.template);
    let stale = cur.is_err();
    let used: Option<CompiledFormat> = cur.ok().or_else(|| compile_template(&d.good).ok());
    let (source, lines) = sample(w, d, files.clone());
    // A line that starts with whitespace, after the first, goes with the line above.
    let cont = |i: usize, l: &str| i > 0 && l.starts_with(|c: char| c.is_whitespace());
    let parents: Vec<(usize, &str)> = lines.iter().enumerate().filter(|(i, l)| !cont(*i, l)).map(|(i, l)| (i, l.as_str())).collect();
    let mut out = view();
    let Some(c) = used else {
        if part == Part::Preview {
            return out;
        }
        return out.child(ui("The preview starts once the template can be read.").mt(px(BLOCK_GAP)).text_color(rgb(pal::FAINT.get())));
    };
    let preview = preview_format(&c, &parents, parents.iter().map(|(i, l)| (*i, *l)));
    // Fields: name, token, the column it fills, and how many lines it was read on.
    let total = parents.len();
    if part == Part::Fields {
        let toks = field_tokens(if stale { &d.good } else { &d.template }, &c.fields);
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
        return out;
    }
    // What the format's reader makes of each line, when it has one (a Reader
    // Plugin reads in the background: `None` until it has).
    let (tel, reading) = match preview_tel(w, d.reader.as_ref(), &lines) {
        TelState::Done(t) => (Some(t), None),
        TelState::Reading(name) => (None, Some(name)),
        TelState::None => (None, None),
    };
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
    if let Some(name) = reading {
        out = out.child(
            view()
                .flex_row()
                .justify_end()
                .mb(px(sp::SM))
                .child(ui(format!("Reading with {name}…")).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())).test_id("format-tel-count")),
        );
    }
    if let Some(t) = &tel {
        let n = t.counts();
        out = out.child(
            view()
                .flex_row()
                .justify_end()
                .mb(px(sp::SM))
                .child(ui(n.summary()).text_size(px(font::MONO)).text_color(rgb(if n.errors == 0 { pal::OK_TEXT.get() } else { pal::ERROR.get() })).test_id("format-tel-count")),
        );
    }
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
        let mut row = view()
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
            .child(ui(note).text_size(px(font::CAP)).text_color(rgb(note_c)));
        if let Some(t) = &tel {
            row = row.child(tel_label(i, t.lines.get(i).and_then(|x| x.as_ref())));
        }
        box_ = box_.child(row);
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
                .font_family(crate::kit::mono_family())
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

// ----- Telemetry --------------------------------------------------------------

use log_core::plugin::{Manifest, Setting, SettingKind};
use log_core::telemetry::Record;
use log_core::telemetry::diag::Level;
use log_core::telemetry::{Src, otlp};
use nsh_core::element::desktop::{MenuItem, popup_menu};
use std::cell::RefCell;

/// The Preview's record-kind label slot: "span start · error" fits, and a
/// line with no label keeps the slot so the lines' text lines up.
const TEL_W: f32 = 120.0;
/// A setting's label in the Telemetry section, and its text field.
const TEL_FIELD_W: f32 = 170.0;
const TEL_INPUT_W: f32 = 220.0;
/// Previews read by a Reader Plugin kept, by plugin, settings and lines.
const PREVIEWS_KEPT: usize = 8;

/// What kind of record a line of the Preview is part of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LineKind {
    Span,
    SpanStart,
    SpanEnd,
    Log,
    /// Part of no record.
    Skip,
}

fn kind_label(k: LineKind) -> &'static str {
    match k {
        LineKind::Span => "Span",
        LineKind::SpanStart => "Span start",
        LineKind::SpanEnd => "Span end",
        LineKind::Log => "Log",
        LineKind::Skip => "Skip",
    }
}

/// The manifest of the installed plugin `name`; None when it is not
/// installed or its `plugin.toml` does not read.
fn manifest_of(name: &str) -> Option<Manifest> {
    Manifest::read_dir(&crate::plugins::store().dir(name)).ok()
}

/// Opens Settings › Plugins (Log Formats while the app has no such page).
fn open_plugins_page(w: Ws) {
    let page = SetPage::ALL.into_iter().find(|p| p.id() == "plugins").unwrap_or(SetPage::Formats);
    crate::settings::open(w, page);
}

/// The heading of the Telemetry section: what reads the format's lines.
/// `version`: the installed plugin's (None: it is not installed).
pub(crate) fn telemetry_title(r: Option<&ReaderRef>, version: Option<&str>) -> String {
    match r {
        None => "Telemetry: none".to_string(),
        Some(ReaderRef::Otlp) => "Telemetry: OTLP (built-in)".to_string(),
        Some(ReaderRef::Plugin(p)) => match version {
            Some(v) => format!("Telemetry: {} {v}", p.name),
            None => format!("Telemetry: {} (not installed)", p.name),
        },
    }
}

/// What "Read with" shows for the reader.
fn reader_label(r: Option<&ReaderRef>, version: Option<&str>) -> String {
    match r {
        None => "None".to_string(),
        Some(ReaderRef::Otlp) => "OTLP JSON Lines".to_string(),
        Some(ReaderRef::Plugin(p)) => match version {
            Some(v) => format!("{} {v}", p.name),
            None => format!("{} (not installed)", p.name),
        },
    }
}

/// Whether `v` is a value of a setting of kind `k`.
fn of_kind(k: SettingKind, v: &Value) -> bool {
    match k {
        SettingKind::Text => v.is_string(),
        SettingKind::Number => v.is_number(),
        SettingKind::Toggle => v.is_boolean(),
    }
}

/// The value setting `s` has for the plugin `p` names: the Log Format's when
/// it is of the setting's type, else the manifest's default (as the plugin
/// is given it, `Manifest::settings_json`).
pub(crate) fn setting_value(p: &PluginRef, s: &Setting) -> Value {
    p.settings.get(&s.key).filter(|v| of_kind(s.kind, v)).cloned().unwrap_or_else(|| s.default.clone())
}

/// The text a setting's field shows: the value typed (a number not read yet
/// stays as typed), else the default.
fn setting_text(p: &PluginRef, s: &Setting) -> String {
    match p.settings.get(&s.key).cloned().unwrap_or_else(|| s.default.clone()) {
        Value::String(t) => t,
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

/// The value a setting's field gives for `text`: a number field keeps what
/// does not read as a number as text, so the plugin gets the default and the
/// field still shows what was typed.
pub(crate) fn typed_value(kind: SettingKind, text: &str) -> Value {
    match kind {
        SettingKind::Number => {
            let t = text.trim();
            if let Ok(i) = t.parse::<i64>() {
                json!(i)
            } else if let Some(n) = t.parse::<f64>().ok().filter(|f| f.is_finite()).and_then(serde_json::Number::from_f64) {
                Value::Number(n)
            } else {
                Value::String(text.to_string())
            }
        }
        SettingKind::Toggle => Value::Bool(text == "true"),
        SettingKind::Text => Value::String(text.to_string()),
    }
}

/// Sets setting `s` of the draft's Reader Plugin to `v`; the default is not written.
fn set_setting(w: Ws, page: &str, s: &Setting, v: Value) {
    edit(w, page, |d| {
        if let Some(ReaderRef::Plugin(p)) = &mut d.reader {
            if v == s.default {
                p.settings.remove(&s.key);
            } else {
                p.settings.insert(s.key.clone(), v);
            }
        }
    });
}

/// Picks what reads the draft's lines ("Read with"). The plugin already
/// picked keeps its settings. OTLP JSON Lines' stays.
fn set_reader(w: Ws, page: &str, r: Option<ReaderRef>) {
    edit(w, page, |d| {
        if d.id == formats::OTLP_FORMAT_ID {
            return;
        }
        let same = match (&d.reader, &r) {
            (Some(ReaderRef::Plugin(a)), Some(ReaderRef::Plugin(b))) => a.name == b.name,
            (a, b) => a == b,
        };
        if !same {
            d.reader = r;
        }
    });
}

/// What the reader made of one line of the Preview.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LineTel {
    pub kind: LineKind,
    pub spans: usize,
    pub logs: usize,
    /// "field: reason" of each error on the line.
    pub errors: Vec<String>,
    /// A line of a record that starts on a line above (a Chunk): it has the
    /// record's label, and is not counted again.
    pub chunk: bool,
}

impl LineTel {
    fn of(kind: LineKind) -> Self {
        LineTel { kind, spans: 0, logs: 0, errors: Vec::new(), chunk: false }
    }
}

/// What the reader made of the Preview's lines, by line (None: a
/// continuation line of an OTLP line, part of the record above).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TelPreview {
    pub lines: Vec<Option<LineTel>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) struct TelCounts {
    pub spans: usize,
    pub logs: usize,
    pub skipped: usize,
    pub errors: usize,
}

impl TelCounts {
    /// "8 spans · 11 logs · 0 skipped · 1 error".
    pub fn summary(&self) -> String {
        format!("{} · {} · {} skipped · {}", plural(self.spans, "span"), plural(self.logs, "log"), self.skipped, plural(self.errors, "error"))
    }
}

impl TelPreview {
    pub fn counts(&self) -> TelCounts {
        let mut n = TelCounts::default();
        for l in self.lines.iter().flatten() {
            n.spans += l.spans;
            n.logs += l.logs;
            if l.kind == LineKind::Skip && l.errors.is_empty() {
                n.skipped += 1;
            }
            if !l.errors.is_empty() {
                n.errors += 1;
            }
        }
        n
    }

    /// `n` lines the reader could not read: why, on the first.
    fn failed(n: usize, why: String) -> Self {
        let mut lines = vec![None; n];
        if let Some(first) = lines.first_mut() {
            *first = Some(LineTel { errors: vec![format!("plugin: {why}")], ..LineTel::of(LineKind::Skip) });
        }
        TelPreview { lines }
    }
}

/// The Preview's telemetry, as far as it is known.
pub(crate) enum TelState {
    /// The format has no reader.
    None,
    /// The Reader Plugin (its name) is reading the lines in the background.
    Reading(String),
    Done(TelPreview),
}

/// The Preview's lines read by `r` (the draft's reader, with the settings
/// being edited). A Reader Plugin reads them off the UI thread, so a plugin
/// that is slow or stuck never holds the editor: `Reading` until it has,
/// then the Preview is drawn again (`tel_read`).
fn preview_tel(w: Ws, r: Option<&ReaderRef>, lines: &[String]) -> TelState {
    match r {
        None => TelState::None,
        Some(ReaderRef::Otlp) => TelState::Done(preview_otlp(lines)),
        Some(ReaderRef::Plugin(p)) => {
            w.fmt.tel_read.get();
            preview_plugin_bg(w, p, lines)
        }
    }
}

/// The OTLP reader over the Preview's lines: each line not a continuation
/// (one that starts with whitespace, after the first) read alone.
pub(crate) fn preview_otlp(lines: &[String]) -> TelPreview {
    let cont = |i: usize, l: &str| i > 0 && l.starts_with(|c: char| c.is_whitespace());
    let mut out = vec![None; lines.len()];
    for (i, l) in lines.iter().enumerate() {
        if cont(i, l) {
            continue;
        }
        let read = otlp::read(l, Src { file: 0, line: i as u64 });
        let kind = match read.records.first() {
            Some(Record::Log(_)) => LineKind::Log,
            Some(_) => LineKind::Span,
            None => LineKind::Skip,
        };
        let spans = read.records.iter().filter(|r| !matches!(r, Record::Log(_))).count();
        let logs = read.records.len() - spans;
        let errors = read.hits.iter().filter(|h| h.level == Level::Error).map(|h| format!("{}: {}", h.field, h.reason)).collect();
        out[i] = Some(LineTel { kind, spans, logs, errors, chunk: false });
    }
    TelPreview { lines: out }
}

type PreviewKey = (PluginRef, Vec<String>);

thread_local! {
    /// Previews read by Reader Plugins (UI thread): None while being read.
    static PLUGIN_PREVIEWS: RefCell<Vec<(PreviewKey, Option<TelPreview>)>> = const { RefCell::new(Vec::new()) };
}

/// [`preview_plugin`] of these lines, read once in the background and kept.
fn preview_plugin_bg(w: Ws, p: &PluginRef, lines: &[String]) -> TelState {
    let key: PreviewKey = (p.clone(), lines.to_vec());
    match PLUGIN_PREVIEWS.with(|c| c.borrow().iter().find(|(k, _)| *k == key).map(|(_, t)| t.clone())) {
        Some(Some(t)) => return TelState::Done(t),
        Some(None) => return TelState::Reading(p.name.clone()),
        None => {}
    }
    PLUGIN_PREVIEWS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= PREVIEWS_KEPT {
            c.remove(0);
        }
        c.push((key.clone(), None));
    });
    let n = lines.len();
    w.root.run(|| {
        spawn(async move {
            let (p, lines) = key.clone();
            let t = blocking(move || preview_plugin(&p, &lines)).await.unwrap_or_else(|_| TelPreview::failed(n, "the reading stopped".into()));
            PLUGIN_PREVIEWS.with(|c| {
                if let Some(e) = c.borrow_mut().iter_mut().find(|(k, _)| *k == key) {
                    e.1 = Some(t);
                }
            });
            w.fmt.tel_read.update(|n| *n += 1);
        })
    });
    TelState::Reading(p.name.clone())
}

/// The Preview's lines read by the Reader Plugin `p` names, with its
/// settings, in one batch read whole (`reread`). A plugin that cannot be
/// used, or fails or runs out of time (the host stops it), says so on the
/// first line. Blocking: [`preview_plugin_bg`] runs it off the UI thread.
pub(crate) fn preview_plugin(p: &PluginRef, lines: &[String]) -> TelPreview {
    let plugin = match crate::plugins::load(&p.name) {
        Ok(l) => l,
        Err(why) => return TelPreview::failed(lines.len(), why),
    };
    let settings = plugin.manifest.settings_json(Some(&p.settings));
    let mut bytes = Vec::new();
    let mut lens = Vec::new();
    for l in lines {
        bytes.extend_from_slice(l.as_bytes());
        bytes.push(b'\n');
        lens.push(l.len() as u32 + 1);
    }
    let batch = log_core::plugin::Batch { first_line: 0, bytes, lens };
    match log_core::plugin::reread(&plugin, &batch, &settings) {
        Ok(full) => plugin_lines(&full, lines.len()),
        Err(e) => TelPreview::failed(lines.len(), e.0),
    }
}

/// The labels of `n` Preview lines from what a plugin read: every line of a
/// record (the Chunks of a Chunked Record) has the record's label, the record
/// counted at its first line; a record that lacks a required field is an
/// error at its first line, as the model drops it (`ReadOut::check`); a line
/// of no record is skipped.
pub(crate) fn plugin_lines(full: &log_core::plugin::FullOut, n: usize) -> TelPreview {
    use log_core::telemetry::SpanPart;
    let light = log_core::plugin::PluginOut {
        spans: full.spans.iter().map(|s| s.light.clone()).collect(),
        logs: full.logs.iter().map(|l| l.light.clone()).collect(),
        strings: full.strings.clone(),
        diags: full.diags.clone(),
        held_from: None,
        stopped: false,
    };
    let mut out = log_core::plugin::to_model::read_out(light);
    out.check();
    let mut lines: Vec<Option<LineTel>> = vec![None; n];
    let mut mark = |first: u64, count: u32, kind: LineKind, span: bool| {
        for k in 0..count.max(1) as u64 {
            let Some(slot) = lines.get_mut((first + k) as usize) else { break };
            let t = slot.get_or_insert_with(|| LineTel { chunk: k > 0, ..LineTel::of(kind) });
            if k == 0 {
                t.kind = kind;
                t.chunk = false;
                if span {
                    t.spans += 1;
                } else {
                    t.logs += 1;
                }
            }
        }
    };
    for s in &out.spans {
        let kind = match s.part {
            SpanPart::Whole => LineKind::Span,
            SpanPart::Start => LineKind::SpanStart,
            SpanPart::End => LineKind::SpanEnd,
        };
        mark(s.lines.first, s.lines.len(), kind, true);
    }
    for l in &out.logs {
        mark(l.lines.first, l.lines.len(), LineKind::Log, false);
    }
    for d in out.diags.iter().filter(|d| d.level == Level::Error) {
        let Some(slot) = lines.get_mut(d.line as usize) else { continue };
        slot.get_or_insert_with(|| LineTel::of(LineKind::Skip)).errors.push(format!("{}: {}", d.field, d.reason));
    }
    for l in &mut lines {
        l.get_or_insert_with(|| LineTel::of(LineKind::Skip));
    }
    TelPreview { lines }
}

/// The record-kind label at the end of a Preview line (the lines of one
/// record all have it); on a line with an error, red, and its field and
/// reason on hover.
fn tel_label(i: usize, t: Option<&LineTel>) -> View {
    let slot = view().w(px(TEL_W)).flex_none().flex_row().justify_end().test_id(&format!("format-tel-line-{}", i + 1));
    let Some(t) = t else { return slot };
    let word = kind_label(t.kind).to_lowercase();
    if t.errors.is_empty() {
        let fg = if t.kind == LineKind::Skip { pal::FAINT.get() } else { pal::FG2.get() };
        return slot.child(chip(word, fg, pal::CHROME.get()));
    }
    let why = t.errors.join("; ");
    let said = if t.kind == LineKind::Skip { "error".to_string() } else { format!("{word} · error") };
    slot.child(view().label(why.clone()).tooltip(tip(why)).test_id(&format!("format-tel-error-{}", i + 1)).child(chip(said, pal::ERROR.get(), pal::ERROR_SOFT.get())))
}

fn tip(t: String) -> View {
    crate::start::tip(t)
}

/// What the Telemetry section draws from: it is built again only when this
/// changes, not at each key typed in a setting (which would lose the focus).
#[derive(Clone, PartialEq)]
struct TelShape {
    open: bool,
    built_in: bool,
    title: String,
    /// What "Read with" shows.
    picked: String,
    /// The plugin picked: its name, and its settings when it is installed.
    plugin: Option<(String, Option<Vec<Setting>>)>,
    otlp: bool,
    mapping_gone: bool,
}

/// The Telemetry section of the editor, between Fields and Preview: folded at
/// first, its heading says what reads the format's lines ("Telemetry: none",
/// "Telemetry: logcat-otel 0.1.0"). Open: "Read with" (None, OTLP JSON
/// Lines, the installed Reader Plugins, Install Plugin…) and the settings of
/// the plugin picked, from its manifest's `[config]`. OTLP JSON Lines' is
/// the built-in reader and cannot be changed here. A format that had a
/// Telemetry Mapping says once that it is gone.
fn telemetry_section(w: Ws, page: String, get: impl Fn() -> Draft + Clone + 'static) -> View {
    let p = page.clone();
    let shape = computed(move || {
        let d = get();
        let manifest = match &d.reader {
            Some(ReaderRef::Plugin(pr)) => manifest_of(&pr.name),
            _ => None,
        };
        let version = manifest.as_ref().map(|m| m.version.clone());
        TelShape {
            open: w.fmt.tel_open.with(|v| v.contains(&p)),
            built_in: d.id == formats::OTLP_FORMAT_ID,
            title: telemetry_title(d.reader.as_ref(), version.as_deref()),
            picked: reader_label(d.reader.as_ref(), version.as_deref()),
            plugin: match &d.reader {
                Some(ReaderRef::Plugin(pr)) => Some((pr.name.clone(), manifest.map(|m| m.config))),
                _ => None,
            },
            otlp: d.reader == Some(ReaderRef::Otlp),
            mapping_gone: d.mapping_gone,
        }
    });
    view().mt(px(BLOCK_GAP)).test_id("format-telemetry").child(dynamic(move || tel_body(w, &page, shape.get())))
}

fn hint(t: impl Into<String>) -> Text {
    ui(t.into()).whitespace_normal().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))
}

fn tel_body(w: Ws, page: &str, s: TelShape) -> View {
    let title = ui(s.title.clone()).font_weight(weight::medium()).text_color(rgb(pal::FG2.get())).test_id("format-telemetry-title");
    if s.built_in {
        return view().child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::LG))
                .test_id("format-telemetry-head")
                .child(title)
                .child(ui("Read by the built-in OTLP reader; it cannot be changed here.").text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))),
        );
    }
    let p = page.to_string();
    let head = row_btn()
        .gap(px(sp::SM))
        .py(px(sp::XS))
        .rounded(px(radius::MD))
        .label(if s.open { "Fold Telemetry" } else { "Open Telemetry" })
        .test_id("format-telemetry-head")
        .on_press(move || {
            w.fmt.tel_open.update(|v| {
                if let Some(i) = v.iter().position(|x| *x == p) {
                    v.remove(i);
                } else {
                    v.push(p.clone());
                }
            })
        })
        .child(icon(if s.open { ic::CHEV_DOWN } else { ic::CHEV_RIGHT }, size::ICON_SM).text_color(rgb(pal::MUTED.get())))
        .child(title);
    let mut out = view().child(view().flex_row().child(head));
    // Said once, folded or not: it goes with the next Save.
    if s.mapping_gone {
        out = out.child(
            ui("Telemetry Mapping is gone: this format's mapping was not kept. To read its lines as spans and log records, choose a Reader Plugin in “Read with”.")
                .whitespace_normal()
                .mt(px(sp::XS))
                .text_size(px(font::SM))
                .text_color(rgb(pal::WARN_TEXT.get()))
                .test_id("format-telemetry-mapping-gone"),
        );
    }
    if !s.open {
        return out;
    }
    let pick = {
        let (p, now, plugin) = (page.to_string(), s.picked.clone(), s.plugin.clone());
        let (none, otlp) = (plugin.is_none() && !s.otlp, s.otlp);
        pick_btn(now, "format-tel-read-with".into(), move || read_with_items(w, &p, none, otlp, plugin.as_ref().map(|x| x.0.as_str())))
    };
    out = out.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(sp::SM))
            .mt(px(sp::SM))
            .child(ui("Read with").w(px(TEL_FIELD_W)).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())))
            .child(pick),
    );
    match &s.plugin {
        None if s.otlp => out.child(hint("Each line is an OTLP/JSON request (resourceSpans, resourceLogs).").mt(px(sp::SM))),
        None => out.child(hint("The lines are not read as spans or log records. Choose OTLP JSON Lines, or a Reader Plugin that reads lines like these.").mt(px(sp::SM))),
        Some((name, None)) => out.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::LG))
                .mt(px(sp::SM))
                .test_id("format-tel-not-installed")
                .child(hint(format!("{name} is not installed: this format's lines are not read as telemetry until it is.")).flex_1())
                .child(text_btn("Open Plugins", "format-tel-open-plugins", move || open_plugins_page(w))),
        ),
        Some((_, Some(config))) if config.is_empty() => out.child(hint("This plugin has no settings.").mt(px(sp::SM))),
        Some((_, Some(config))) => {
            out = out.child(cap("Settings").mt(px(sp::MD)).mb(px(sp::XS)));
            for st in config {
                out = out.child(setting_row(w, page, st));
            }
            out
        }
    }
}

/// The items of "Read with": None, OTLP JSON Lines, every Reader Plugin
/// installed (one that cannot be used says why), Install Plugin….
fn read_with_items(w: Ws, page: &str, none: bool, otlp: bool, plugin: Option<&str>) -> Vec<MenuItem> {
    let pick = |r: Option<ReaderRef>| {
        let p = page.to_string();
        move || set_reader(w, &p, r.clone())
    };
    let mut items = vec![MenuItem::new("None").checked(none).on_select(pick(None)), MenuItem::new("OTLP JSON Lines").checked(otlp).on_select(pick(Some(ReaderRef::Otlp))), MenuItem::separator()];
    let listed = crate::plugins::store().list();
    for l in &listed {
        items.push(match &l.manifest {
            Ok(m) => MenuItem::new(format!("{} {}", m.name, m.version)).checked(plugin == Some(m.name.as_str())).on_select(pick(Some(ReaderRef::Plugin(PluginRef { name: m.name.clone(), settings: Default::default() })))),
            Err(e) => MenuItem::new(format!("{} — {e}", l.name)).disabled(true),
        });
    }
    if let Some(name) = plugin.filter(|n| !listed.iter().any(|l| l.name == *n)) {
        items.push(MenuItem::new(format!("{name} (not installed)")).checked(true).disabled(true));
    }
    if listed.is_empty() && plugin.is_none() {
        items.push(MenuItem::new("No Reader Plugin installed").disabled(true));
    }
    items.push(MenuItem::separator());
    items.push(MenuItem::new("Install Plugin…").on_select(move || open_plugins_page(w)));
    items
}

/// One setting of the plugin picked: its label, and a text field, a number
/// field or a switch with its value (the default until it is changed).
fn setting_row(w: Ws, page: &str, st: &Setting) -> View {
    let id = format!("format-tel-setting-{}", st.key);
    let control = match st.kind {
        SettingKind::Toggle => {
            let (p, st2) = (page.to_string(), st.clone());
            let on = move |p: &str| match draft(w, p).and_then(|d| d.reader) {
                Some(ReaderRef::Plugin(pr)) => setting_value(&pr, &st2) == Value::Bool(true),
                _ => false,
            };
            let (p2, st3) = (p.clone(), st.clone());
            let on2 = on.clone();
            pressable()
                .flex_none()
                .label(st.label.clone())
                .test_id(&id)
                .on_press(move || set_setting(w, &p2, &st3, Value::Bool(!on2(&p2))))
                .child(dynamic(move || switch(on(&p))))
        }
        kind => {
            let (pv, pc, sv, sc) = (page.to_string(), page.to_string(), st.clone(), st.clone());
            view().child(
                input()
                    .w(px(TEL_INPUT_W))
                    .h(px(size::BTN))
                    .px(px(sp::SM))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(rgb(pal::LINE.get()))
                    .font_family(crate::kit::mono_family())
                    .text_size(px(font::MONO))
                    .label(st.label.clone())
                    .placeholder(setting_text(&PluginRef::default(), st))
                    .value(move || match draft(w, &pv).and_then(|d| d.reader) {
                        Some(ReaderRef::Plugin(pr)) => setting_text(&pr, &sv),
                        _ => String::new(),
                    })
                    .on_change(move |t: &str| set_setting(w, &pc, &sc, typed_value(kind, t)))
                    .test_id(&id),
            )
        }
    };
    view()
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .py(px(sp::XS))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_FAINT.get()))
        .test_id(&format!("{id}-row"))
        .child(ui(st.label.clone()).w(px(TEL_FIELD_W)).flex_none().text_size(px(font::MONO)).text_color(rgb(pal::FG2.get())))
        .child(control)
}

/// A small button that opens a menu, saying what is picked.
fn pick_btn(label: String, id: String, items: impl Fn() -> Vec<MenuItem> + 'static) -> View {
    pressable()
        .h(px(size::BTN))
        .px(px(sp::MD))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .test_id(&id)
        .on_press(move || {
            let _ = popup_menu(items());
        })
        .child(mono(label).text_color(rgb(pal::FG2.get())))
        .child(ui("▾").text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get())))
}

#[cfg(test)]
mod telemetry_tests {
    use super::*;
    use log_core::plugin::{FullLog, FullOut as PFull, FullSpan, Lines as PLines, PluginLog, PluginSpan, SpanKind as PKind, SpanPart as PPart, StatusCode as PStatus};

    fn span(first: u64, count: u32, span_id: u8) -> FullSpan {
        FullSpan {
            light: PluginSpan {
                lines: PLines { first, count },
                part: PPart::Whole,
                trace_id: [0xab; 16],
                span_id: [span_id; 8],
                parent: None,
                name: 0,
                service: 0,
                kind: PKind::Internal,
                status: PStatus::Unset,
                start_ns: Some(1_765_900_000_000_000_000),
                end_ns: Some(1_765_900_000_412_000_000),
            },
            status_message: String::new(),
            attrs: Vec::new(),
            resource: Vec::new(),
            events: Vec::new(),
        }
    }

    fn log(line: u64) -> FullLog {
        FullLog { light: PluginLog { lines: PLines { first: line, count: 1 }, time_ns: 1_765_900_000_000_000_000, severity: 9, trace_id: None, span_id: None, service: 0 }, body: "order placed".into(), attrs: Vec::new() }
    }

    #[test]
    fn the_heading_says_what_reads_the_format() {
        let p = ReaderRef::Plugin(PluginRef { name: "logcat-otel".into(), settings: Default::default() });
        assert_eq!(telemetry_title(None, None), "Telemetry: none");
        assert_eq!(telemetry_title(Some(&ReaderRef::Otlp), None), "Telemetry: OTLP (built-in)");
        assert_eq!(telemetry_title(Some(&p), Some("0.1.0")), "Telemetry: logcat-otel 0.1.0");
        assert_eq!(telemetry_title(Some(&p), None), "Telemetry: logcat-otel (not installed)");
        assert_eq!(reader_label(Some(&p), Some("0.1.0")), "logcat-otel 0.1.0");
    }

    // Spec log-format-editor, "Đếm trên Preview": 20 lines, 6 of them Chunks of 2 spans,
    // 11 log records, 2 lines of no record, 1 span without a span id.
    #[test]
    fn the_preview_counts_records_and_chunks_share_a_label() {
        let mut out = PFull { strings: vec!["GET /orders".into()], ..PFull::default() };
        out.spans.push(span(0, 3, 1));
        out.spans.push(span(3, 3, 2));
        for line in 6..17 {
            out.logs.push(log(line));
        }
        out.spans.push(span(19, 1, 0));
        let t = plugin_lines(&out, 20);
        assert_eq!(t.counts().summary(), "2 spans · 11 logs · 2 skipped · 1 error");
        for i in 0..6 {
            assert_eq!(t.lines[i].as_ref().unwrap().kind, LineKind::Span, "line {i}: every Chunk has the span's label");
        }
        assert!(t.lines[1].as_ref().unwrap().chunk && !t.lines[0].as_ref().unwrap().chunk);
        assert_eq!(t.lines[6].as_ref().unwrap().kind, LineKind::Log);
        assert_eq!(t.lines[17].as_ref().unwrap().kind, LineKind::Skip);
        let bad = t.lines[19].as_ref().unwrap();
        assert_eq!(bad.errors, vec!["span id: missing".to_string()]);
    }

    #[test]
    fn a_plugin_that_cannot_read_says_so_on_the_first_line() {
        let t = TelPreview::failed(5, "timed out".into());
        assert_eq!(t.lines[0].as_ref().unwrap().errors, vec!["plugin: timed out".to_string()]);
        assert_eq!(t.counts().errors, 1);
    }

    #[test]
    fn otlp_lines_are_counted_by_the_otlp_reader() {
        let lines = vec![
            r#"{"resourceSpans":[{"scopeSpans":[{"spans":[{"traceId":"5b8efff798038103d269b633813fc60c","spanId":"eee19b7ec3c1b174","name":"POST /orders","startTimeUnixNano":"1765900000000000000","endTimeUnixNano":"1765900000412000000"}]}]}]}"#.to_string(),
            "not otlp".to_string(),
        ];
        let t = preview_otlp(&lines);
        assert_eq!(t.lines[0].as_ref().unwrap().kind, LineKind::Span);
        assert_eq!(t.counts().spans, 1);
    }

    #[test]
    fn a_setting_takes_the_formats_value_of_its_type_else_the_default() {
        let st = Setting { key: "tag".into(), kind: SettingKind::Text, default: json!("OTel"), label: "Log tag".into() };
        let mut p = PluginRef { name: "logcat-otel".into(), settings: Default::default() };
        assert_eq!(setting_value(&p, &st), json!("OTel"));
        p.settings.insert("tag".into(), json!("Trace"));
        assert_eq!(setting_value(&p, &st), json!("Trace"));
        p.settings.insert("tag".into(), json!(3));
        assert_eq!(setting_value(&p, &st), json!("OTel"), "a value of another type is not used");
        assert_eq!(typed_value(SettingKind::Number, "42"), json!(42));
        assert_eq!(typed_value(SettingKind::Number, "1.5"), json!(1.5));
        assert_eq!(typed_value(SettingKind::Number, "4x"), json!("4x"), "kept as typed; the plugin gets the default");
    }
}
