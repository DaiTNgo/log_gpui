//! Edit… on a Remote File or a Live Glob of a Live Log Space, and Stop
//! watching / Resume watching a Live Glob.
//!
//! A Remote File (one added by its path) changes its path, Device or
//! Starting Time in place: it keeps its place in the Log Space and its File
//! View. Only a new Starting Time reads the same file again (its Bookmarks
//! keep the lines read so far, as no longer held); another path or Device
//! makes it another file, so its lines go, from its Bookmarks too.
//!
//! A Live Glob changes its pattern, folder or Device in place: files that
//! still match go on untouched, files that stop matching are removed (as
//! Remove from Log Space does: they are not Gone), new matches are added.
//! The dialog lists the folder first and previews `+N files · −M files · K
//! kept`; Save does what it showed. A Stopped Live Glob stays stopped: it
//! adds nothing until it is resumed.
//!
//! The dialog is a small card over the window, as Rename… is: Esc or a click
//! outside cancels, nothing changes until Save.

use super::held::LiveFile;
use crate::device::{self, FileEntry, Follow};
use crate::devices::Conn;
use crate::kit::*;
use crate::picker::{Recent, Verb};
use crate::picker_ui::{Since, go_button, orow, seg};
use crate::saved::SourceSpec;
use crate::state::*;
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use std::rc::Rc;
use std::time::Duration;

/// Width of the card.
const CARD_W: f32 = 520.0; // token-ok: one-of-a-kind card width, room for a long path
/// The card's padding.
const CARD_PAD: f32 = 18.0; // token-ok: the card's own padding, as Rename…'s
/// Gap between the window top and the card (one-of-a-kind).
const BACKDROP_TOP: f32 = 120.0; // token-ok: card sits in the upper third
/// The path or folder field, and the glob or time field.
const FIELD_W: f32 = 340.0; // token-ok: a path on a Device
const FIELD_SM_W: f32 = 170.0; // token-ok: a glob or a time

/// A Live Glob as its Log Space keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GlobSpec {
    pub device: String,
    /// The folder, ending with `/`.
    pub dir: String,
    /// The glob, in the file name only.
    pub pattern: String,
    pub stopped: bool,
}

impl GlobSpec {
    /// `/var/log/api/*.log`.
    pub fn pat(&self) -> String {
        format!("{}{}", self.dir, self.pattern)
    }
}

/// What the dialog edits.
#[derive(Clone, PartialEq, Debug)]
pub enum Editing {
    /// A Remote File of the Live Log Space `id`, added by its path.
    File { id: u64, device: String, path: String, start: Option<String> },
    /// A Live Glob of the Live Log Space `id`.
    Glob { id: u64, glob: GlobSpec },
}

/// The folder listed for the values typed: Device, folder, and what it holds (None: being read).
type Listing = (String, String, Option<Result<Vec<FileEntry>, String>>);

/// The Edit… dialog (on `Live`).
#[derive(Clone, Copy)]
pub struct EditState {
    pub editing: Signal<Option<Editing>>,
    pub device: Signal<String>,
    /// The path typed (a Remote File), or the folder (a Live Glob).
    pub path: Signal<String>,
    /// The glob typed (a Live Glob).
    pub pattern: Signal<String>,
    pub since: Signal<Since>,
    /// The time typed when `since` is a time.
    pub at: Signal<String>,
    listing: Signal<Option<Listing>>,
    /// The Device the dialog started connecting (once: after a failure it says why).
    tried: Signal<String>,
    /// Why Save changed nothing.
    pub error: Signal<Option<String>>,
    field: ElementRef,
}

impl Default for EditState {
    fn default() -> Self {
        Self::new()
    }
}

impl EditState {
    pub fn new() -> Self {
        EditState {
            editing: signal(None),
            device: signal(String::new()),
            path: signal(String::new()),
            pattern: signal(String::new()),
            since: signal(Since::Newest),
            at: signal(String::new()),
            listing: signal(None),
            tried: signal(String::new()),
            error: signal(None),
            field: element_ref(),
        }
    }
}

/// What a Starting Time kept shows as in the dialog: its choice, and the time typed.
pub fn since_of(start: Option<&str>) -> (Since, String) {
    match start.map(str::trim) {
        None | Some("") => (Since::Newest, String::new()),
        Some("1h") => (Since::Hour, String::new()),
        Some("24h") => (Since::Day, String::new()),
        Some(t) => (Since::Time, t.to_string()),
    }
}

/// The Live Globs of the Log Space `id`, as kept.
pub fn globs(w: Ws, id: u64) -> Vec<GlobSpec> {
    w.spaces.with_untracked(|v| {
        v.iter()
            .find(|e| e.id == id)
            .map(|e| {
                e.sources
                    .iter()
                    .filter_map(|s| match s {
                        SourceSpec::LiveGlob { device, dir, pattern, stopped, .. } => Some(GlobSpec { device: device.clone(), dir: dir.clone(), pattern: pattern.clone(), stopped: *stopped }),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// The Starting Time of `path` on `device` in the Log Space `id`, when it was
/// added by its path (a file a Live Glob brought is not kept one by one).
pub fn kept_file(w: Ws, id: u64, device: &str, path: &str) -> Option<Option<String>> {
    if device == crate::os_words::LOCAL_DEVICE {
        return None;
    }
    w.spaces.with_untracked(|v| {
        v.iter().find(|e| e.id == id).and_then(|e| {
            e.sources.iter().find_map(|s| match s {
                SourceSpec::RemoteFile { device: d, path: p, starting_time } if d == device && p == path => Some(starting_time.clone()),
                _ => None,
            })
        })
    })
}

/// Whether the source `s` is the Live Glob `g` (whatever files it brought).
fn is_spec(s: &SourceSpec, g: &GlobSpec) -> bool {
    matches!(s, SourceSpec::LiveGlob { stopped, .. } if *stopped == g.stopped) && s.is_glob(&g.device, &g.dir, &g.pattern)
}

/// Whether `path` is in the folder `dir` and its name matches `pattern`.
fn matches(dir: &str, pattern: &str, path: &str) -> bool {
    device::dir_of(path) == dir && log_core::glob::Glob::new(pattern).is_match(&path[dir.len()..])
}

/// The Live Globs of the Log Space `id` that brought `path` on `device`.
pub fn globs_of_file(w: Ws, id: u64, device: &str, path: &str) -> Vec<GlobSpec> {
    if kept_file(w, id, device, path).is_some() {
        return Vec::new();
    }
    globs(w, id).into_iter().filter(|g| g.device == device && matches(&g.dir, &g.pattern, path)).collect()
}

/// The files of the Log Space `id` the Live Glob `g` brought: on its
/// Device, in its folder, matching it, and not added by their path.
fn glob_files(w: Ws, id: u64, g: &GlobSpec) -> Vec<String> {
    let kept: Vec<String> = w.spaces.with_untracked(|v| {
        v.iter()
            .find(|e| e.id == id)
            .map(|e| e.sources.iter().filter_map(|s| if let SourceSpec::RemoteFile { device, path, .. } = s { (*device == g.device).then(|| path.clone()) } else { None }).collect())
            .unwrap_or_default()
    });
    w.live.info.with(|m| {
        m.get(&id)
            .map(|i| {
                i.files
                    .iter()
                    .filter(|f| f.device == g.device)
                    .filter_map(|f| if let Follow::File(p) = &f.what { Some(p.clone()) } else { None })
                    .filter(|p| matches(&g.dir, &g.pattern, p) && !kept.contains(p))
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Keeps with the Live Glob `pat` on `device` of the Log Space `id` the
/// files it brought, as followed now: on its Device, in its folder, matching
/// it, and not added by their path. A Stopped Live Glob opened again follows
/// only those ([`reopen_picks`]). Nothing while the Log Space does not read.
pub(crate) fn keep_glob_files(w: Ws, id: u64, device: &str, pat: &str) {
    let dir = device::dir_of(pat);
    let pattern = pat.strip_prefix(dir.as_str()).unwrap_or(pat);
    let followed = super::read_space(id, |ls| ls.files.iter().filter(|f| f.device == device).filter_map(|f| if let Follow::File(p) = &f.what { Some(p.clone()) } else { None }).collect::<Vec<String>>());
    let Some(followed) = followed else { return };
    let brought: Vec<String> = followed.into_iter().filter(|p| matches(&dir, pattern, p) && kept_file(w, id, device, p).is_none()).collect();
    let stale = w.spaces.with_untracked(|v| {
        v.iter()
            .find(|e| e.id == id)
            .is_some_and(|e| e.sources.iter().any(|s| s.is_glob(device, &dir, pattern) && !matches!(s, SourceSpec::LiveGlob { files: Some(f), .. } if *f == brought)))
    });
    if !stale {
        return;
    }
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == id) {
            for s in e.sources.iter_mut() {
                if s.is_glob(device, &dir, pattern)
                    && let SourceSpec::LiveGlob { files, .. } = s
                {
                    *files = Some(brought.clone());
                }
            }
        }
    });
}

/// What a Live Glob `pat` opened again follows of `entries` (its folder
/// now), within Files per Live Glob `cap`: the names, the newest first, and
/// how many more match and wait. A Stopped Live Glob that kept the files it
/// brought (`had`) follows only those still there and adds no new match
/// (rule L23); the others are not brought back, as a Gone file is not. One
/// not stopped, or saved before its files were kept, follows every match.
pub(crate) fn reopen_picks(pat: &str, entries: &[FileEntry], cap: usize, stopped: bool, had: Option<&[String]>) -> (Vec<String>, usize) {
    let Some(had) = had.filter(|_| stopped) else { return device::glob_newest(pat, entries, cap) };
    let dir = device::dir_of(pat);
    let still: Vec<FileEntry> = entries.iter().filter(|e| had.iter().any(|p| p.strip_prefix(dir.as_str()) == Some(e.name.as_str()))).cloned().collect();
    device::glob_newest(pat, &still, cap)
}

/// What Edit… of a Live Glob does to the files of its Live Log Space.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlobPlan {
    /// Paths to follow (the newest first, within Files per Live Glob).
    pub add: Vec<String>,
    /// Paths of the glob's files that stop matching: removed from the Log Space (not Gone).
    pub remove: Vec<String>,
    /// Paths of the glob's files that still match: untouched.
    pub keep: Vec<String>,
}

impl GlobPlan {
    /// `+1 file · −2 files · 3 kept`.
    pub fn summary(&self) -> String {
        format!("+{} · −{} · {} kept", plural(self.add.len(), "file"), plural(self.remove.len(), "file"), self.keep.len())
    }
}

/// What editing a Live Glob into `pat` (its folder and glob) does. `own`:
/// the paths of the files the glob brought; `same_device`: the Device did
/// not change; `others`: the Log Space's other files on that Device;
/// `entries`: the new folder as listed; `cap`: Files per Live Glob. Files
/// that still match stay; the rest of `own` goes; what `pat` matches and the
/// space does not have comes, the newest first, within `cap` counted as the
/// glob's watch counts it (every file of the space), unless it is `stopped`.
pub fn plan_glob_edit(same_device: bool, pat: &str, own: &[String], others: &[String], entries: &[FileEntry], cap: usize, stopped: bool) -> GlobPlan {
    let dir = device::dir_of(pat);
    let pattern = pat.strip_prefix(dir.as_str()).unwrap_or(pat);
    let (keep, remove): (Vec<String>, Vec<String>) = own.iter().cloned().partition(|p| same_device && matches(&dir, pattern, p));
    if stopped {
        return GlobPlan { add: Vec::new(), remove, keep };
    }
    let followed: Vec<String> = keep.iter().chain(others.iter()).cloned().collect();
    let room = cap.saturating_sub(followed.len());
    let (picks, _) = device::glob_newest(pat, entries, cap);
    let add = picks.into_iter().map(|n| format!("{dir}{n}")).filter(|p| !followed.contains(p)).take(room).collect();
    GlobPlan { add, remove, keep }
}

/// Edit… on file `i` of the Live Log Space `id`, a Remote File added by its path.
pub fn edit_file(w: Ws, id: u64, i: usize) {
    let Some((device, what)) = w.live.info.with_untracked(|m| m.get(&id).and_then(|info| info.files.get(i).map(|f| (f.device.clone(), f.what.clone())))) else { return };
    let Follow::File(path) = what else { return };
    let Some(start) = kept_file(w, id, &device, &path) else { return };
    let e = w.live.edit;
    let (since, at) = since_of(start.as_deref());
    e.device.set(device.clone());
    e.path.set(path.clone());
    e.pattern.set(String::new());
    e.since.set(since);
    e.at.set(at);
    open(w, Editing::File { id, device, path, start });
}

/// Edit glob…: the Live Glob `g` of the Live Log Space `id`.
pub fn edit_glob(w: Ws, id: u64, g: &GlobSpec) {
    let e = w.live.edit;
    e.device.set(g.device.clone());
    e.path.set(g.dir.clone());
    e.pattern.set(g.pattern.clone());
    e.since.set(Since::Newest);
    e.at.set(String::new());
    open(w, Editing::Glob { id, glob: g.clone() });
}

fn open(w: Ws, ed: Editing) {
    let e = w.live.edit;
    // Listed again: files may have come or gone since.
    e.listing.set(None);
    e.error.set(None);
    e.tried.set(String::new());
    e.editing.set(Some(ed));
    let f = e.field;
    set_timeout(Duration::from_millis(30), move || f.focus());
}

fn cancel(w: Ws) {
    let e = w.live.edit;
    e.editing.set(None);
    e.error.set(None);
    // A Device it was signing in to, still asking: the question is cancelled.
    let tried = e.tried.get_untracked();
    if !tried.is_empty() {
        let rt = w.dev.rt_of(&tried);
        if rt.conn == Conn::Connecting && (rt.ask.is_some() || rt.host_key.is_some()) {
            crate::devices::release_quiet(w, &tried);
        }
        e.tried.set(String::new());
    }
}

/// Lists the folder of what is typed, connecting its Device first.
pub fn install(w: Ws) {
    let e = w.live.edit;
    effect(move || {
        let Some(ed) = e.editing.get() else { return };
        let name = e.device.get();
        let typed = e.path.get();
        let dir = match ed {
            Editing::File { .. } => device::dir_of(typed.trim()),
            Editing::Glob { .. } => folder(&typed),
        };
        let Some(d) = w.dev.get(&name).filter(|d| d.kind.has_files()) else { return };
        let conn = w.dev.rt.with(|m| m.get(&d.name).map(|r| r.conn)).unwrap_or_default();
        if d.supported() && conn != Conn::On {
            untracked(|| {
                if conn == Conn::Off && e.tried.get() != d.name {
                    e.tried.set(d.name.clone());
                    crate::devices::connect_quiet(w, &d.name);
                }
            });
            return;
        }
        if !dir.starts_with('/') {
            return;
        }
        untracked(|| {
            if e.listing.with(|l| l.as_ref().is_some_and(|(n, p, _)| *n == d.name && *p == dir)) {
                return;
            }
            e.listing.set(Some((d.name.clone(), dir.clone(), None)));
            w.root.run(|| {
                spawn(async move {
                    let (d2, dir2) = (d.clone(), dir.clone());
                    let r = blocking(move || device::remote().list(&d2, &dir2)).await.unwrap_or_else(|err| Err(err.to_string()));
                    // Only while this folder is still the one asked for.
                    if e.listing.with_untracked(|l| l.as_ref().is_some_and(|(n, p, r)| *n == d.name && *p == dir && r.is_none())) {
                        e.listing.set(Some((d.name.clone(), dir, Some(r))));
                    }
                })
            });
        });
    });
}

/// A folder typed, ending with `/`.
fn folder(typed: &str) -> String {
    let t = typed.trim();
    if t.is_empty() || t.ends_with('/') { t.to_string() } else { format!("{t}/") }
}

/// What Save would do now.
#[derive(Clone, Debug, PartialEq)]
enum Check {
    /// Nothing changed: Save is off.
    Same,
    /// Not known yet (connecting, listing): Save is off.
    Wait(String),
    /// Not valid: Save is off, and why.
    Bad(String),
    /// A Remote File: what Save does, and whether it makes it another file.
    File { note: String, other: bool },
    /// A Live Glob: what Save does to its files.
    Glob(GlobPlan),
}

/// The folder `dir` on `device` as listed, or why Save waits or cannot.
fn listed(w: Ws, device: &str, dir: &str) -> Result<Vec<FileEntry>, Check> {
    let e = w.live.edit;
    let rt = w.dev.rt_of(device);
    if w.dev.get(device).is_some_and(|d| d.supported() && d.kind.has_files()) && rt.conn != Conn::On {
        if rt.conn == Conn::Off && e.tried.get() == device && !rt.error.is_empty() {
            return Err(Check::Bad(format!("Could not connect to {device}: {}", rt.error)));
        }
        return Err(Check::Wait(format!("Connecting to {device}…")));
    }
    match e.listing.get() {
        Some((n, p, Some(Ok(v)))) if n == device && p == dir => Ok(v),
        Some((n, p, Some(Err(err)))) if n == device && p == dir => Err(Check::Bad(format!("Can't list {dir} on {device}: {err}"))),
        _ => Err(Check::Wait(format!("Looking in {dir} on {device}…"))),
    }
}

/// Whether what is typed can be saved, and what Save does (tracked: the dialog shows it).
fn check(w: Ws) -> Check {
    let e = w.live.edit;
    let Some(ed) = e.editing.get() else { return Check::Same };
    let device = e.device.get();
    if w.dev.get(&device).is_none() {
        return Check::Bad(format!("No Device called {device}"));
    }
    match ed {
        Editing::File { id, device: old_device, path: old_path, start: old_start } => {
            let path = e.path.get().trim().to_string();
            let since = e.since.get();
            let at = e.at.get();
            let start = since.start(&at);
            if !path.starts_with('/') || path.ends_with('/') {
                return Check::Bad(format!("Type the path of a file on {device}: /var/log/api/app.log"));
            }
            if device::is_glob(&path) {
                return Check::Bad("A path names one file: a glob is added with Follow other files…".into());
            }
            if since == Since::Time && start.is_none() {
                return Check::Bad("Type the time to start from: 10:00 or 2026-12-12 09:30".into());
            }
            let same_file = device == old_device && path == old_path;
            if same_file && start == old_start {
                return Check::Same;
            }
            if same_file {
                return Check::File { note: format!("Reads it again from {}", since.label(&at)), other: false };
            }
            let space = w.name_of(id).unwrap_or_default();
            if device != old_device && super::read_space(id, |ls| ls.files.len()).unwrap_or(0) > 1 {
                return Check::Bad(format!("{space} follows files on {old_device} only: follow {device}'s files in a new Live Log Space"));
            }
            if device == old_device && super::followed_files(w, id).contains(&path) {
                return Check::Bad(format!("{path} is already in {space}"));
            }
            let dir = device::dir_of(&path);
            let entries = match listed(w, &device, &dir) {
                Ok(v) => v,
                Err(c) => return c,
            };
            let base = path[dir.len()..].to_string();
            let note = if entries.iter().any(|x| !x.is_dir && x.name == base) { format!("{base} is there") } else { format!("No {base} in {dir} yet: it is read once it appears") };
            Check::File { note, other: true }
        }
        Editing::Glob { id, glob: old } => {
            let dir = folder(&e.path.get());
            let pattern = e.pattern.get().trim().to_string();
            if !dir.starts_with('/') {
                return Check::Bad(format!("Type a folder on {device}: /var/log/api/"));
            }
            if pattern.is_empty() || pattern.contains('/') {
                return Check::Bad("The glob is only in the file name: *.log".into());
            }
            if device == old.device && dir == old.dir && pattern == old.pattern {
                return Check::Same;
            }
            let space = w.name_of(id).unwrap_or_default();
            let new = GlobSpec { device: device.clone(), dir: dir.clone(), pattern: pattern.clone(), stopped: old.stopped };
            if globs(w, id).iter().any(|g| g.device == new.device && g.dir == new.dir && g.pattern == new.pattern) {
                return Check::Bad(format!("{} is already a Live Glob of {space}", new.pat()));
            }
            let own = glob_files(w, id, &old);
            let others: Vec<String> = super::followed_files(w, id).into_iter().filter(|p| !own.contains(p)).collect();
            let same_device = device == old.device;
            let commands = w.live.info.with(|m| m.get(&id).is_some_and(|i| i.files.iter().any(|f| f.what.is_stream())));
            if !same_device && (!others.is_empty() || commands) {
                return Check::Bad(format!("{space} follows files on {} only: follow {device}'s files in a new Live Log Space", old.device));
            }
            let entries = match listed(w, &device, &dir) {
                Ok(v) => v,
                Err(c) => return c,
            };
            let cap = w.set.prefs.with_untracked(|p| p.number("globFiles")).max(1) as usize;
            // On another Device the space keeps none of its files (checked above).
            let others_there: &[String] = if same_device { &others } else { &[] };
            let plan = plan_glob_edit(same_device, &new.pat(), &own, others_there, &entries, cap, old.stopped);
            let total = w.live.info.with(|m| m.get(&id).map_or(0, |i| i.files.len()));
            if total + plan.add.len() <= plan.remove.len() {
                return Check::Bad(format!("Nothing of {} on {device} now: {space} would have no file left", new.pat()));
            }
            Check::Glob(plan)
        }
    }
}

/// Save: does what the dialog shows; why not, in the dialog.
fn save(w: Ws) {
    let e = w.live.edit;
    let Some(ed) = e.editing.get_untracked() else { return };
    let done = match (ed, untracked(|| check(w))) {
        (Editing::File { id, device, path, .. }, Check::File { .. }) => {
            let (to, typed) = (e.device.get_untracked(), e.path.get_untracked());
            let start = e.since.get_untracked().start(&e.at.get_untracked());
            apply_file(w, id, &device, &path, &to, typed.trim(), start)
        }
        (Editing::Glob { id, glob }, Check::Glob(plan)) => {
            let new = GlobSpec { device: e.device.get_untracked(), dir: folder(&e.path.get_untracked()), pattern: e.pattern.get_untracked().trim().to_string(), stopped: glob.stopped };
            apply_glob(w, id, &glob, &new, plan)
        }
        (_, Check::Bad(why)) => Err(why),
        _ => return,
    };
    match done {
        Ok(()) => {
            e.editing.set(None);
            e.error.set(None);
            e.tried.set(String::new());
        }
        Err(why) => e.error.set(Some(why)),
    }
}

/// `app.log` of `/var/log/api/app.log`.
fn base_of(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

/// Edit… saved on the Remote File `from_path` on `from_device` of the Live
/// Log Space `id`: it is followed as `path` on `device` from `start` in its
/// place. The same file with another Starting Time is read again; another
/// file takes its place, its lines gone. The Log Space keeps the new values.
pub fn apply_file(w: Ws, id: u64, from_device: &str, from_path: &str, device: &str, path: &str, start: Option<String>) -> Result<(), String> {
    let Some(d) = w.dev.get(device) else { return Err(format!("No Device called {device}")) };
    let space = w.name_of(id).unwrap_or_default();
    let old = Follow::File(from_path.to_string());
    let new = Follow::File(path.to_string());
    let found = super::read_space(id, |ls| {
        let i = ls.files.iter().position(|f| f.device == from_device && f.what == old)?;
        let mixed = ls.files.iter().enumerate().any(|(j, f)| j != i && f.device != device);
        let taken = ls.files.iter().enumerate().any(|(j, f)| j != i && f.device == device && f.what == new);
        let names: Vec<String> = ls.files.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, f)| f.name.clone()).collect();
        Some((i, mixed, taken, names))
    })
    .flatten();
    let Some((i, mixed, taken, names)) = found else { return Err(format!("{from_path} is no longer in {space}")) };
    if mixed {
        return Err(format!("{space} follows files on {from_device} only: follow {device}'s files in a new Live Log Space"));
    }
    if taken {
        return Err(format!("{path} is already in {space}"));
    }
    let window = super::limits(w).window;
    let handle = device::remote().follow_from(&d, &new, window, start.as_deref()).map_err(|e| format!("Could not follow {device}:{path}: {e}"))?;
    let same = device == from_device && path == from_path;
    let was = if same {
        super::with_space(id, |ls| ls.reread(i, handle));
        None
    } else {
        let base = base_of(path);
        let lib = crate::formats::library();
        let name = crate::space::numbered(&base, &names);
        let own = crate::formats::format_for(&lib, std::path::Path::new(&base));
        let f = LiveFile::new(name, device.to_string(), new.clone(), handle, super::options_for(&lib, &base), window).with_own(own);
        super::with_space(id, |ls| ls.swap(i, f)).flatten()
    };
    // The Log Space follows the new values when it opens again, in the same place among its sources.
    let spec = SourceSpec::RemoteFile { device: device.to_string(), path: path.to_string(), starting_time: start.clone() };
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == id) {
            match e.sources.iter().position(|s| super::is_source_of(s, from_device, &old)) {
                Some(k) => e.sources[k] = spec.clone(),
                None => e.sources.push(spec.clone()),
            }
        }
    });
    crate::picker_ui::keep_recent(w, Recent { name: device.to_string(), paths: vec![path.into()], device: Some(device.to_string()), verb: Verb::Follow, glob: None, at: crate::picker::now() });
    super::tick_space(w, id, true);
    // The title names the file shown: its new name, as Rename… does.
    if w.file.with_untracked(|f| f.as_ref().is_some_and(|f| f.id == id)) {
        if let Some(name) = w.name_of(id) {
            w.shown_name.set(name);
        }
    }
    if device != from_device {
        // The connection to a Device nothing reads any more ends.
        crate::devices::release(w, from_device);
    }
    let since = since_of(start.as_deref());
    match was {
        None => w.say(format!("Reading {} again from {} in {space}", base_of(path), since.0.label(&since.1))),
        Some(was) => w.say(format!("{space} follows {device}:{path} in place of {was} — the file on {from_device} is unchanged")),
    }
    log::info!("live edit: Live Log Space {id}: a Remote File edited ({})", if same { "Starting Time" } else { "path or Device" });
    Ok(())
}

/// Edit… saved on the Live Glob `old` of the Live Log Space `id`: it
/// becomes `new`, and `plan` (as the dialog showed it) is done: the files
/// that still match stay untouched, those that stop matching are removed
/// (not Gone), new matches are followed. A Stopped Live Glob stays stopped.
pub fn apply_glob(w: Ws, id: u64, old: &GlobSpec, new: &GlobSpec, plan: GlobPlan) -> Result<(), String> {
    let Some(d) = w.dev.get(&new.device) else { return Err(format!("No Device called {}", new.device)) };
    let space = w.name_of(id).unwrap_or_default();
    let found = super::read_space(id, |ls| {
        let out: Vec<usize> = plan.remove.iter().filter_map(|p| ls.files.iter().position(|f| f.device == old.device && f.what == Follow::File(p.clone()))).collect();
        let mixed = ls.files.iter().enumerate().any(|(j, f)| !out.contains(&j) && f.device != new.device);
        let left = ls.files.len() - out.len();
        let names: Vec<String> = ls.files.iter().map(|f| f.name.clone()).collect();
        (out, mixed, left, names)
    });
    let Some((mut out, mixed, left, mut names)) = found else { return Err(format!("{space} does not read now")) };
    if mixed {
        return Err(format!("{space} follows files on {} only: follow {}'s files in a new Live Log Space", old.device, new.device));
    }
    // The files that come: opened before anything changes.
    let window = super::limits(w).window;
    let lib = crate::formats::library();
    let mut files = Vec::new();
    let mut joined = Vec::new();
    let mut failed = Vec::new();
    for p in &plan.add {
        let base = base_of(p);
        match device::remote().follow_from(&d, &Follow::File(p.clone()), window, None) {
            Ok(handle) => {
                let name = crate::space::numbered(&base, &names);
                names.push(name.clone());
                let own = crate::formats::format_for(&lib, std::path::Path::new(&base));
                files.push(LiveFile::new(name, new.device.clone(), Follow::File(p.clone()), handle, super::options_for(&lib, &base), window).with_own(own));
                joined.push(p.clone());
            }
            Err(e) => failed.push(format!("{base}: {e}")),
        }
    }
    if left + files.len() == 0 {
        for f in &files {
            f.send(log_core::live::SourceCommand::Close);
        }
        return Err(format!("Nothing of {} on {} now: {space} would have no file left", new.pat(), new.device));
    }
    out.sort_unstable();
    out.dedup();
    let gone = super::with_space(id, |ls| ls.regroup(files, out.clone())).unwrap_or_default();
    // The File Views of the files taken out close; those after them move up.
    for &i in out.iter().rev() {
        w.file_removed(id, i);
    }
    // The glob keeps the files it brought: those kept and those that joined.
    let brought: Vec<String> = plan.keep.iter().chain(joined.iter()).cloned().collect();
    let now = SourceSpec::LiveGlob { device: new.device.clone(), dir: new.dir.clone(), pattern: new.pattern.clone(), stopped: new.stopped, files: Some(brought.clone()) };
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == id) {
            match e.sources.iter().position(|s| is_spec(s, old)) {
                Some(k) => e.sources[k] = now.clone(),
                None => e.sources.push(now.clone()),
            }
        }
    });
    // The old glob's watch ends; the new one watches unless it is stopped.
    super::picker::end_watch(id, &old.device, &old.pat());
    if !new.stopped {
        super::picker::watch_glob(w, id, new.device.clone(), new.pat());
    }
    let paths: Vec<std::path::PathBuf> = brought.into_iter().map(Into::into).collect();
    crate::picker_ui::keep_recent(w, Recent { name: new.device.clone(), paths, device: Some(new.device.clone()), verb: Verb::Follow, glob: Some(new.pat()), at: crate::picker::now() });
    super::tick_space(w, id, true);
    // A file taken out was shown alone, or the files after it moved up: the whole space shows.
    if !gone.is_empty() && w.file.with_untracked(|f| f.as_ref().is_some_and(|f| f.id == id && f.part.is_some())) {
        let sp = w.loaded_space_untracked(id);
        w.activate(sp);
    }
    if old.device != new.device {
        crate::devices::release(w, &old.device);
    }
    if !failed.is_empty() {
        log::warn!("live edit: follow glob files failed: {} (Device {}): {}", failed.len(), new.device, failed.join(", "));
        w.say(format!("Could not follow {}", failed.join(", ")));
    }
    let added = joined.len();
    let done = GlobPlan { add: joined, remove: plan.remove.clone(), keep: plan.keep.clone() };
    w.say(format!("{} is now {} on {} in {space}: {}", old.pat(), new.pat(), new.device, done.summary()));
    log::info!("live edit: Live Log Space {id}: a Live Glob edited (+{} −{} {} kept)", added, gone.len(), plan.keep.len());
    Ok(())
}

/// Stop watching (`stopped`) or Resume watching the Live Glob `g` of the
/// Log Space `id`. Stopped, its files keep reading live, but no new matching
/// file is added; resumed, it looks at once (files that appeared meanwhile
/// join), then watches again. Kept with the Log Space: it stays so when the
/// Project opens again.
pub fn set_glob_stopped(w: Ws, id: u64, g: &GlobSpec, stopped: bool) {
    let mut found = false;
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == id) {
            // The files it brought stay kept with it.
            if let Some(SourceSpec::LiveGlob { stopped: s, .. }) = e.sources.iter_mut().find(|s| is_spec(s, g)) {
                *s = stopped;
                found = true;
            }
        }
    });
    if !found {
        return;
    }
    let pat = g.pat();
    if stopped {
        super::picker::end_watch(id, &g.device, &pat);
        crate::activity::record("live-glob", "stopped watching".to_string());
        w.say(format!("Stopped watching {pat} on {} — its files keep reading; new matching files are not added until you resume", g.device));
    } else {
        if super::is_live(w, id) {
            super::picker::watch_glob_now(w, id, g.device.clone(), pat.clone());
        }
        crate::activity::record("live-glob", "resumed watching".to_string());
        w.say(format!("Resumed watching {pat} on {}: new matching files join", g.device));
    }
}

// ----- the dialog -------------------------------------------------------------

/// A mono field of the dialog, `w_px` wide.
fn field(w_px: f32, label: &'static str, id: &'static str) -> nsh_core::element::Input {
    input().w(px(w_px)).h(px(size::BTN)).px(px(sp::SM)).rounded(px(radius::MD)).border_1().border_color(rgb(pal::LINE.get())).font_family(MONO).text_size(px(font::MONO)).label(label).test_id(id)
}

/// A chip per Device whose files can be followed; the one typed is chosen.
fn device_chips(w: Ws) -> impl IntoElement {
    let e = w.live.edit;
    dynamic(move || {
        let cur = e.device.get();
        let mut v = view().flex_row().flex_wrap().items_center().gap(px(sp::XS));
        for d in super::picker::followable(w) {
            let here = d.name == cur;
            let n = d.name.clone();
            v = v.child(
                view()
                    .h(px(size::BTN_SM))
                    .px(px(sp::MD))
                    .flex_row()
                    .items_center()
                    .rounded(px(radius::FULL))
                    .border_1()
                    .border_color(rgb(if here { pal::ACCENT_BORDER.get() } else { pal::LINE.get() }))
                    .bg(rgb(if here { pal::SELECTED.get() } else { pal::BG.get() }))
                    .cursor_pointer()
                    .test_id(&format!("live-edit-device-{}", d.name))
                    .on_press(move || {
                        e.error.set(None);
                        e.device.set(n.clone());
                    })
                    .child(ui(d.name.clone()).text_size(px(font::SM)).text_color(rgb(if here { pal::ACCENT.get() } else { pal::MUTED.get() }))),
            );
        }
        v
    })
}

/// Start from: the newest lines, the last hour or day, or a time typed.
fn start_row(w: Ws) -> impl IntoElement {
    let e = w.live.edit;
    dynamic(move || {
        let since = e.since.get();
        let s = |label: &str, v: Since, id: &str| {
            (
                label.to_string(),
                since == v,
                id.to_string(),
                Rc::new(move || {
                    e.error.set(None);
                    e.since.set(v);
                }) as Rc<dyn Fn()>,
            )
        };
        let mut row = view().flex_row().items_center().gap(px(sp::MD)).child(seg(vec![s("Newest lines", Since::Newest, "live-edit-newest"), s("Last 1h", Since::Hour, "live-edit-1h"), s("Last 24h", Since::Day, "live-edit-24h"), s("A time…", Since::Time, "live-edit-time")]));
        if since == Since::Time {
            row = row.child(field(FIELD_SM_W, "Start from", "live-edit-at").placeholder("10:00 or 2026-12-12 09:30").value(e.at).on_change(move |t: &str| {
                e.error.set(None);
                e.at.set(t.to_string());
            }));
        }
        orow("Start from", row)
    })
}

/// What Save would do, or why it cannot: under the fields.
fn status(w: Ws) -> View {
    let e = w.live.edit;
    let line = |t: String, color: u32, id: &str| view().child(ui(t).text_size(px(font::MONO)).text_color(rgb(color)).test_id(id));
    if let Some(why) = e.error.get() {
        return line(why, pal::ERROR.get(), "live-edit-error");
    }
    let glob = e.editing.with(|x| matches!(x, Some(Editing::Glob { .. })));
    match check(w) {
        Check::Same => line(if glob { "Change the glob, the folder or the Device to save".into() } else { "Change the path, the Device or the Starting Time to save".into() }, pal::FAINT.get(), "live-edit-same"),
        Check::Wait(t) => {
            let device = e.device.get();
            let mut v = view().gap(px(sp::MD)).child(line(t, pal::FAINT.get(), "live-edit-wait"));
            // The Device asks something (a password, a host key to trust) before it lists.
            if w.dev.rt_of(&device).conn == Conn::Connecting {
                v = v.child(crate::devices::tab::sign_in(w, device));
            }
            v
        }
        Check::Bad(t) => line(t, pal::ERROR.get(), "live-edit-error"),
        Check::File { note, other } => {
            let mut v = view().gap(px(sp::XS)).child(line(note, pal::FG2.get(), "live-edit-note"));
            if other {
                v = v.child(line("Another file: the lines read so far go, and leave their Bookmarks".into(), pal::WARN_TEXT.get(), "live-edit-warn"));
            }
            v
        }
        Check::Glob(plan) => {
            let mut v = view().gap(px(sp::XS)).child(line(plan.summary(), pal::FG.get(), "live-edit-preview"));
            let stopped = e.editing.with(|x| matches!(x, Some(Editing::Glob { glob, .. }) if glob.stopped));
            if stopped {
                v = v.child(line("Stopped: matching files are added when you resume".into(), pal::MUTED.get(), "live-edit-stopped"));
            }
            v
        }
    }
}

pub fn overlay(w: Ws) -> impl IntoElement {
    let e = w.live.edit;
    when(move || e.editing.with(|x| x.is_some()), move || {
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| cancel(w));
        let Some(ed) = e.editing.get_untracked() else { return view() };
        let (title, was, glob) = match &ed {
            Editing::File { device, path, .. } => ("Edit Remote File", format!("{device}:{path}"), false),
            Editing::Glob { glob, .. } => ("Edit Live Glob", format!("{}:{}", glob.device, glob.pat()), true),
        };
        let edited = move || e.error.set(None);
        let mut card = dialog_surface(CARD_W)
            .p(px(CARD_PAD))
            .gap(px(sp::LG))
            .test_id("live-edit")
            .on_press(|| {})
            .child(ui(title).text_size(px(font::TITLE)).font_weight(weight::semibold()).text_color(rgb(pal::FG.get())))
            .child(mono(was).truncate().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id("live-edit-was"))
            .child(orow("Device", device_chips(w)));
        if glob {
            card = card
                .child(orow(
                    "Folder",
                    field(FIELD_W, "Folder", "live-edit-folder").value(e.path).on_change(move |s: &str| {
                        edited();
                        e.path.set(s.to_string());
                    }).element_ref(&e.field),
                ))
                .child(orow(
                    "Files",
                    field(FIELD_SM_W, "Glob", "live-edit-pattern").placeholder("*.log").value(e.pattern).on_change(move |s: &str| {
                        edited();
                        e.pattern.set(s.to_string());
                    }),
                ));
        } else {
            card = card
                .child(orow(
                    "Path",
                    field(FIELD_W, "Path", "live-edit-path").value(e.path).on_change(move |s: &str| {
                        edited();
                        e.path.set(s.to_string());
                    }).element_ref(&e.field),
                ))
                .child(start_row(w));
        }
        card = card.child(dynamic(move || status(w))).child(
            view()
                .flex_row()
                .gap(px(sp::MD))
                .pt(px(sp::XS))
                .child(spacer())
                .child(crate::devices::tab::button("Cancel", "live-edit-cancel", false, move || cancel(w)))
                .child(dynamic(move || {
                    let can = matches!(check(w), Check::File { .. } | Check::Glob(_)) && e.error.with(Option::is_none);
                    go_button("Save", "live-edit-save", can, move || save(w))
                })),
        );
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .pt(px(BACKDROP_TOP))
            .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(rgba(pal::BACKDROP.get())).test_id("live-edit-backdrop").on_press(move || cancel(w)))
            .child(card)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, modified: u64) -> FileEntry {
        FileEntry { name: name.into(), is_dir: false, size: 1, modified: Some(modified) }
    }

    fn at(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| format!("/var/log/app/{n}")).collect()
    }

    #[test]
    fn a_narrower_glob_keeps_what_still_matches_and_removes_the_rest() {
        let own = at(&["app-1.log", "app-2.log", "worker.log"]);
        let entries = vec![entry("app-1.log", 3), entry("app-2.log", 2), entry("worker.log", 1)];
        let plan = plan_glob_edit(true, "/var/log/app/app-*.log", &own, &[], &entries, 50, false);
        assert_eq!(plan, GlobPlan { add: vec![], remove: at(&["worker.log"]), keep: at(&["app-1.log", "app-2.log"]) });
        assert_eq!(plan.summary(), "+0 files · −1 file · 2 kept");
    }

    #[test]
    fn a_wider_glob_adds_new_matches_but_not_files_added_by_their_path() {
        let own = at(&["app-1.log"]);
        let others = at(&["db.log"]);
        let entries = vec![entry("app-1.log", 3), entry("worker.log", 2), entry("db.log", 1), entry("notes.txt", 9)];
        let plan = plan_glob_edit(true, "/var/log/app/*.log", &own, &others, &entries, 50, false);
        assert_eq!(plan, GlobPlan { add: at(&["worker.log"]), remove: vec![], keep: at(&["app-1.log"]) });
    }

    #[test]
    fn another_folder_or_device_keeps_nothing() {
        let own = at(&["a.log", "b.log"]);
        let entries = vec![entry("c.log", 1)];
        let plan = plan_glob_edit(true, "/var/log/app2/*.log", &own, &[], &entries, 50, false);
        assert_eq!(plan, GlobPlan { add: vec!["/var/log/app2/c.log".into()], remove: own.clone(), keep: vec![] });
        let entries = vec![entry("a.log", 1), entry("b.log", 2)];
        let plan = plan_glob_edit(false, "/var/log/app/*.log", &own, &[], &entries, 50, false);
        assert_eq!(plan.keep, Vec::<String>::new());
        assert_eq!((plan.add.len(), plan.remove.len()), (2, 2));
    }

    #[test]
    fn a_stopped_glob_adds_nothing_and_the_limit_counts_every_file() {
        let own = at(&["app-1.log", "worker.log"]);
        let entries = vec![entry("app-1.log", 1), entry("app-2.log", 5), entry("app-3.log", 4), entry("worker.log", 1)];
        let plan = plan_glob_edit(true, "/var/log/app/app-*.log", &own, &[], &entries, 50, true);
        assert_eq!(plan, GlobPlan { add: vec![], remove: at(&["worker.log"]), keep: at(&["app-1.log"]) });
        // Files per Live Glob is 2: one kept, room for the newest one more.
        let plan = plan_glob_edit(true, "/var/log/app/app-*.log", &own, &[], &entries, 2, false);
        assert_eq!(plan.add, at(&["app-2.log"]));
    }

    #[test]
    fn a_stopped_glob_opened_again_follows_only_the_files_it_had_still_there() {
        const PAT: &str = "/var/log/app/*.log";
        let entries = vec![entry("app-1.log", 1), entry("app-2.log", 2), entry("app-3.log", 3), entry("notes.txt", 4)];
        // app-3.log came while it was stopped: not followed; gone.log is not there any more.
        let had = at(&["app-1.log", "app-2.log", "gone.log"]);
        assert_eq!(reopen_picks(PAT, &entries, 50, true, Some(had.as_slice())), (vec!["app-2.log".to_string(), "app-1.log".to_string()], 0));
        // Not stopped (or resumed): every match, the newest first.
        assert_eq!(reopen_picks(PAT, &entries, 50, false, Some(had.as_slice())).0, vec!["app-3.log", "app-2.log", "app-1.log"]);
        // Saved before its files were kept: every match, as before.
        assert_eq!(reopen_picks(PAT, &entries, 50, true, None).0, vec!["app-3.log", "app-2.log", "app-1.log"]);
        // Nothing of it left: nothing, not every match.
        assert_eq!(reopen_picks(PAT, &entries, 50, true, Some(&[] as &[String])), (Vec::<String>::new(), 0));
        // Files per Live Glob still counts.
        assert_eq!(reopen_picks(PAT, &entries, 1, true, Some(had.as_slice())), (vec!["app-2.log".to_string()], 1));
    }

    #[test]
    fn a_starting_time_shows_as_its_choice() {
        assert_eq!(since_of(None), (Since::Newest, String::new()));
        assert_eq!(since_of(Some("1h")), (Since::Hour, String::new()));
        assert_eq!(since_of(Some("24h")), (Since::Day, String::new()));
        assert_eq!(since_of(Some("10:00")), (Since::Time, "10:00".to_string()));
    }
}
