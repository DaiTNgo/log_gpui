//! Live Log Spaces: files followed on a Device as they grow (and Remote
//! Commands, whose output is the log). Each one is a tab like a Static Log
//! Space, its files merged by timestamp; new lines are added at the end of
//! the view, which stays at the bottom until the user scrolls up.
//!
//! The lines come from a source per file (`device::Remote::follow`: log_core's
//! `RemoteFileSource` / `RemoteCommandSource` over SSH, a fake in tests).
//! A pump takes what they sent every [`TICK`], and the space shown gets a new
//! build with the new rows at its end (`held`), so Search, Filter and the
//! rest see the lines as they come.
//!
//! The log tab's top bar has Pause and Clear while the tab is live, and the
//! ⋯ menu Load more and Download (a Remote File) or Save output (a Remote
//! Command). Breaks show above rows: older lines that left the Live Window
//! (with Load more), a cleared file, a rotated file, a lost connection.

pub mod held;
pub mod picker;
pub mod ui;

use crate::device::{self, Follow};
use crate::state::*;
use held::{Limits, LiveFile, LiveSpace, Top};
use nsh_core::prelude::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often the sources are read.
pub const TICK: Duration = Duration::from_millis(150);

thread_local! {
    /// The Live Log Spaces, by space id (the UI thread owns them).
    static SPACES: RefCell<HashMap<u64, LiveSpace>> = RefCell::new(HashMap::new());
}

fn with_space<T>(id: u64, f: impl FnOnce(&mut LiveSpace) -> T) -> Option<T> {
    SPACES.with(|s| s.borrow_mut().get_mut(&id).map(f))
}

/// What one file of a Live Log Space shows.
#[derive(Clone, PartialEq, Debug)]
pub struct FileInfo {
    pub name: String,
    pub device: String,
    /// `prod-2:/var/log/api/app.log`, or `prod-2$ kubectl logs -f worker`.
    pub label: String,
    pub what: Follow,
    pub live: bool,
    pub status: String,
    pub top: Top,
    /// Lost since, the next try, and the seconds until it.
    pub lost: Option<(String, u32, u64)>,
    pub held: usize,
}

/// What a Live Log Space shows, for the top bar, the Breaks and the status bar.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Info {
    pub paused: Option<String>,
    pub waiting: usize,
    pub files: Vec<FileInfo>,
    /// Breaks drawn above rows of the merged view, by row.
    pub breaks: Arc<BTreeMap<usize, String>>,
    /// Breaks below the last row.
    pub trailing: Vec<String>,
    pub can_load_more: bool,
    pub limits: Limits,
}

/// The Live part of the window's state (one field on `Ws`).
#[derive(Clone, Copy)]
pub struct Live {
    /// Every Live Log Space, by id.
    pub info: Signal<HashMap<u64, Info>>,
    /// The view shows its newest row (Follow is on).
    pub at_end: Signal<bool>,
    /// Rows added while the view was scrolled up.
    pub unseen: Signal<usize>,
    pub pk: picker::PkState,
    running: Signal<bool>,
}

impl Default for Live {
    fn default() -> Self {
        Self::new()
    }
}

impl Live {
    pub fn new() -> Self {
        Live { info: signal(HashMap::new()), at_end: signal(true), unseen: signal(0), pk: picker::PkState::new(), running: signal(false) }
    }
}

/// The settings Live files read by.
pub fn limits(w: Ws) -> Limits {
    w.set.prefs.with_untracked(|p| Limits {
        window: p.number("liveWindow").max(1) as usize,
        step: p.number("loadMore").max(1) as usize,
        full: p.number("fullRead").max(1) as usize,
    })
}

/// The Live Log Space shown (its id and what it shows), if the tab shows one.
pub fn shown(w: Ws) -> Option<(u64, Option<usize>, Info)> {
    let (id, part) = w.file.with(|f| f.as_ref().map(|f| (f.id, f.part)))?;
    w.live.info.with(|m| m.get(&id).cloned()).map(|i| (id, part, i))
}

/// The one Device a Live Log Space follows files on.
pub fn device_of(w: Ws, id: u64) -> Option<String> {
    w.live.info.with(|m| m.get(&id).and_then(|i| i.files.first().map(|f| f.device.clone())))
}

/// The paths a Live Log Space follows (not its commands).
pub fn followed_files(w: Ws, id: u64) -> Vec<String> {
    w.live.info.with_untracked(|m| {
        m.get(&id)
            .map(|i| i.files.iter().filter_map(|f| if let Follow::File(p) = &f.what { Some(p.clone()) } else { None }).collect())
            .unwrap_or_default()
    })
}

pub fn is_live(w: Ws, id: u64) -> bool {
    w.live.info.with(|m| m.contains_key(&id))
}

/// What the Log Spaces sidebar shows of a Live Log Space.
pub struct SidebarInfo {
    /// `live`, or `3/4` files live.
    pub state: String,
    pub tooltip: String,
    /// Each file's Device.
    pub devices: Vec<String>,
}

pub fn sidebar(w: Ws, id: u64) -> Option<SidebarInfo> {
    let info = w.live.info.with(|m| m.get(&id).cloned())?;
    let total = info.files.len();
    let live = info.files.iter().filter(|f| f.live).count();
    let mut devices: Vec<String> = info.files.iter().map(|f| f.device.clone()).collect();
    let state = if info.paused.is_some() { "paused".to_string() } else if total > 1 { format!("{live}/{total}") } else { "live".to_string() };
    let tooltip = match info.files.as_slice() {
        [one] => format!("{} · Live", one.label),
        fs => {
            let mut on = devices.clone();
            on.dedup();
            format!("Live Log Space · {} files on {}", fs.len(), on.join(", "))
        }
    };
    devices.truncate(total);
    Some(SidebarInfo { state, tooltip, devices })
}

/// The Live Log Spaces, by id and name (for "Follow … in").
pub fn spaces(w: Ws) -> Vec<(u64, String)> {
    let ids: Vec<u64> = w.live.info.with(|m| m.keys().copied().collect());
    w.spaces.with(|v| v.iter().filter(|s| ids.contains(&s.id)).map(|s| (s.id, s.space.name.clone())).collect())
}

/// Where a file of this computer is followed: its Live Log Space's "Device".
pub const THIS_MAC: &str = "This Mac";

/// Follows `what` on the Device `device` in the Live Log Space `into`, or
/// in a new one called `name` (None: the Device's name, numbered if taken).
pub fn follow(w: Ws, device: &str, what: Vec<Follow>, into: Option<u64>, name: Option<String>) {
    follow_since(w, device, what, into, name, None);
}

/// As [`follow`], reading each file from its Starting Time `start` (a span
/// such as `1h`, or a time; None: its newest lines).
pub fn follow_since(w: Ws, device: &str, what: Vec<Follow>, into: Option<u64>, name: Option<String>, start: Option<String>) {
    let Some(d) = w.dev.get(device) else {
        w.say(format!("No Device called {device}"));
        return;
    };
    let window = limits(w).window;
    let on = d.name.clone();
    follow_with(w, &on, what, into, name, Vec::new(), move |f| device::remote().follow_from(&d, f, window, start.clone()));
}

/// Follows files of this computer as they grow, in the Live Log Space `into`
/// (one that follows this computer) or a new one called `name`; `names` are
/// the files' names, in the order of `paths`.
pub fn follow_local(w: Ws, paths: Vec<std::path::PathBuf>, into: Option<u64>, name: Option<String>, names: Vec<String>) {
    use log_core::live::LineSource;
    let window = limits(w).window;
    let what = paths.iter().map(|p| Follow::File(p.display().to_string())).collect();
    follow_with(w, THIS_MAC, what, into, name, names, move |f| match f {
        Follow::File(p) => Ok(log_core::live::LocalFileSource::new(p, tail_offset(std::path::Path::new(p), window)).spawn()),
        Follow::Command(_) => Err("This Mac runs no commands as a log".into()),
    });
}

/// Where to start reading a local file so about its last `window` lines come
/// first: a guess by bytes, moved to the start of a line.
fn tail_offset(path: &std::path::Path, window: usize) -> u64 {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else { return 0 };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let from = len.saturating_sub(window as u64 * 160);
    if from == 0 {
        return 0;
    }
    let mut buf = vec![0u8; 64 * 1024];
    if f.seek(SeekFrom::Start(from)).is_err() {
        return 0;
    }
    let n = f.read(&mut buf).unwrap_or(0);
    match buf[..n].iter().position(|&b| b == b'\n') {
        Some(i) => from + i as u64 + 1,
        None => from,
    }
}

/// The Live Log Space that `what` joins: `into`, or a new one called `name`.
/// `open` starts reading one of them.
fn follow_with(w: Ws, device: &str, what: Vec<Follow>, into: Option<u64>, name: Option<String>, names: Vec<String>, open: impl Fn(&Follow) -> Result<log_core::live::SourceHandle, String>) {
    if what.is_empty() {
        return;
    }
    let lim = limits(w);
    let into = into.filter(|id| is_live(w, *id));
    // A Live Log Space reads from one Device: files of another go in a space of their own.
    if let Some(on) = into.and_then(|id| device_of(w, id)).filter(|on| *on != device) {
        w.say(format!("{} follows files on {on} only: follow {device}'s files in a new Live Log Space", w.spaces.with_untracked(|v| v.iter().find(|s| Some(s.id) == into).map(|s| s.space.name.clone())).unwrap_or_default()));
        return;
    }
    let id = into.unwrap_or_else(|| {
        let id = w.next_id.get_untracked();
        w.next_id.set(id + 1);
        id
    });
    let space_name = match into {
        Some(id) => w.spaces.with_untracked(|v| v.iter().find(|s| s.id == id).map(|s| s.space.name.clone())).unwrap_or_default(),
        None => {
            let taken = w.spaces.with_untracked(|v| v.iter().map(|s| s.space.name.clone()).collect::<Vec<_>>());
            name.unwrap_or_else(|| crate::space::numbered(device, &taken))
        }
    };
    let lib = crate::formats::library();
    let mut added = Vec::new();
    let mut failed = Vec::new();
    let mut names = names.into_iter();
    SPACES.with(|s| {
        let mut s = s.borrow_mut();
        let ls = s.entry(id).or_insert_with(|| LiveSpace::new(space_name.clone(), lim));
        for f in what {
            let given = names.next().filter(|n| !n.trim().is_empty());
            let base = match &f {
                Follow::File(p) => p.rsplit(['/', '\\']).next().unwrap_or(p).to_string(),
                Follow::Command(c) => command_name(c),
            };
            // A file already followed here is not followed twice.
            if ls.files.iter().any(|x| x.device == device && x.what == f) {
                continue;
            }
            match open(&f) {
                Ok(handle) => {
                    let taken: Vec<String> = ls.files.iter().map(|x| x.name.clone()).collect();
                    let name = given.unwrap_or_else(|| crate::space::numbered(&base, &taken));
                    let options = options_for(&lib, &base);
                    ls.add(LiveFile::new(name.clone(), device.to_string(), f, handle, options, lim.window));
                    added.push(name);
                }
                Err(e) => failed.push(format!("{base}: {e}")),
            }
        }
        if ls.files.is_empty() {
            s.remove(&id);
        }
    });
    if !failed.is_empty() {
        w.say(format!("Could not follow {}", failed.join(", ")));
    }
    if added.is_empty() {
        return;
    }
    start(w);
    // The tab shows at once (its lines come with the next pump).
    tick_space(w, id, true);
    if let Some(sp) = w.spaces.with_untracked(|v| v.iter().find(|s| s.id == id).cloned()) {
        w.activate(Some(sp));
        w.list.scroll_to_end(false);
        w.live.at_end.set(true);
        w.live.unseen.set(0);
    }
    let into_text = if into.is_some() { space_name.clone() } else { format!("a new Live Log Space “{space_name}”") };
    w.say(format!("Following {} of {device} in {into_text}", added.join(", ")));
}

/// `kubectl logs -f worker` -> `worker`: a Remote Command's name in its space.
pub fn command_name(c: &str) -> String {
    c.split_whitespace().filter(|t| !t.starts_with('-')).last().unwrap_or(c).to_string()
}

/// How a Live file is read: by the Log Format its name picks, else Auto-detect.
fn options_for(lib: &[log_core::log_format::LogFormat], name: &str) -> log_core::index::indexing::IndexOptions {
    let format = crate::formats::format_for(lib, std::path::Path::new(name))
        .and_then(|f| log_core::log_format::compile_template(&f.template).ok())
        .map(Arc::new);
    log_core::index::indexing::IndexOptions { format, ..Default::default() }
}

/// Starts the pump (once per window).
fn start(w: Ws) {
    if w.live.running.get_untracked() {
        return;
    }
    w.live.running.set(true);
    w.root.run(|| {
        set_interval(TICK, move || tick(w));
    });
}

fn tick(w: Ws) {
    let ids: Vec<u64> = SPACES.with(|s| s.borrow().keys().copied().collect());
    let open: Vec<u64> = w.spaces.with_untracked(|v| v.iter().map(|s| s.id).collect());
    let mut left: Vec<String> = Vec::new();
    for id in ids {
        // A space whose tab was closed stops reading.
        if !open.contains(&id) {
            SPACES.with(|s| {
                if let Some(ls) = s.borrow_mut().remove(&id) {
                    ls.close();
                }
            });
            w.live.info.update(|m| {
                if let Some(i) = m.remove(&id) {
                    left.extend(i.files.into_iter().map(|f| f.device));
                }
            });
            continue;
        }
        tick_space(w, id, false);
    }
    // The connection to a Device nothing reads any more ends.
    left.sort();
    left.dedup();
    for d in left {
        crate::devices::release(w, &d);
    }
}

/// Reads what the sources of space `id` sent, builds the space again if it
/// changed (adding the new rows), and tells the UI.
fn tick_space(w: Ws, id: u64, first: bool) {
    let Some((changed, said, built)) = with_space(id, |ls| {
        let changed = ls.pump();
        let said = std::mem::take(&mut ls.said);
        let built = ls.build(RULER_BUCKETS, CONTENTS_LABELS);
        (changed, said, built)
    }) else {
        return;
    };
    for s in said {
        w.say(s);
    }
    if let Some(space) = built {
        let shared = SharedSpace { id, space: space.clone(), part: None };
        let before = w.spaces.with_untracked(|v| v.iter().find(|s| s.id == id).map(|s| s.space.len()));
        let mut v = w.spaces.get_untracked();
        match v.iter().position(|s| s.id == id) {
            Some(i) => v[i] = shared.clone(),
            None => v.push(shared.clone()),
        }
        w.spaces.set(v);
        // The tab shown takes the new build without moving: its selection and place stay.
        let showing = w.file.with_untracked(|f| f.as_ref().filter(|f| f.id == id).map(|f| f.part));
        match showing {
            Some(None) => {
                w.stats.set(Some(space.stats.clone()));
                w.file.set(Some(shared));
            }
            Some(Some(i)) => {
                if let Some(alone) = space.alone(i) {
                    w.stats.set(Some(alone.stats.clone()));
                    w.file.set(Some(SharedSpace { id, space: alone, part: Some(i) }));
                }
            }
            None => {}
        }
        if showing.is_some() {
            let grew = space.len().saturating_sub(before.unwrap_or(0));
            if !w.live.at_end.get_untracked() && grew > 0 {
                w.live.unseen.set(w.live.unseen.get_untracked() + grew);
            }
        }
    }
    let lost = with_space(id, |ls| ls.files.iter().any(|f| f.lost.is_some())).unwrap_or(false);
    if changed || first || lost || w.live.info.with_untracked(|m| !m.contains_key(&id)) {
        let space = w.spaces.with_untracked(|v| v.iter().find(|s| s.id == id).map(|s| s.space.clone()));
        let info = with_space(id, |ls| info_of(ls, space.as_deref())).unwrap_or_default();
        if w.live.info.with_untracked(|m| m.get(&id) != Some(&info)) {
            w.live.info.update(|m| {
                m.insert(id, info);
            });
        }
    }
}

fn info_of(ls: &LiveSpace, space: Option<&crate::space::Space>) -> Info {
    let breaks = space.map(|s| ls.break_rows(s)).unwrap_or_default();
    let now = Instant::now();
    Info {
        paused: ls.paused.clone(),
        waiting: ls.waiting(),
        files: ls
            .files
            .iter()
            .map(|f| FileInfo {
                name: f.name.clone(),
                device: f.device.clone(),
                label: f.label(),
                what: f.what.clone(),
                live: f.status == log_core::live::SourceStatus::Live,
                status: f.status.label(),
                top: f.top(&ls.limits),
                lost: f.lost.as_ref().map(|l| (l.at.clone(), l.tries, l.next.saturating_duration_since(now).as_secs_f32().ceil() as u64)),
                held: f.held(),
            })
            .collect(),
        breaks: Arc::new(breaks),
        trailing: ls.trailing_breaks(),
        can_load_more: ls.can_load_more(),
        limits: ls.limits,
    }
}

/// Runs `f` on the Live Log Space shown, then shows what changed at once.
fn on_shown(w: Ws, f: impl FnOnce(&mut LiveSpace)) -> bool {
    let Some((id, _, _)) = shown(w) else { return false };
    if with_space(id, f).is_none() {
        return false;
    }
    tick_space(w, id, true);
    true
}

/// Pause: new lines wait, nothing is lost; the view, Filter and Bottom View do not change.
pub fn pause(w: Ws) {
    let name = w.space_name();
    if on_shown(w, |ls| ls.pause()) {
        w.say(format!("Paused {name} — new lines wait, nothing is lost"));
    }
}

pub fn resume(w: Ws) {
    let name = w.space_name();
    if on_shown(w, |ls| ls.resume()) {
        w.say(format!("Resumed {name}"));
        if w.live.at_end.get_untracked() {
            w.list.scroll_to_end(false);
        }
    }
}

pub fn toggle_pause(w: Ws) {
    match shown(w) {
        Some((_, _, i)) if i.paused.is_some() => resume(w),
        Some(_) => pause(w),
        None => {}
    }
}

pub fn is_paused(w: Ws) -> bool {
    shown(w).is_some_and(|(_, _, i)| i.paused.is_some())
}

/// Clear: the lines received so far leave the view; the files are unchanged.
/// Rename… on a Live Log Space or one of its files: the space is built
/// again from the lines held, under the new name. `false` when `t` is not live.
pub fn rename(w: Ws, t: crate::actions::Target, new: String) -> bool {
    use crate::actions::Target;
    let (id, file) = match t {
        Target::Space(id) => (id, None),
        Target::File(id, i) => (id, Some(i)),
    };
    if !with_space(id, |ls| ls.rename(file, new.clone())).unwrap_or(false) {
        return false;
    }
    tick_space(w, id, true);
    if w.file.with_untracked(|f| f.as_ref().is_some_and(|f| f.id == id)) {
        if let Some(name) = w.spaces.with_untracked(|v| v.iter().find(|s| s.id == id).map(|s| s.space.name.clone())) {
            w.shown_name.set(name);
        }
    }
    true
}

/// Remove from Log Space on a file of a Live Log Space of several: it stops
/// being followed, and the space is built again without it. `false` when
/// the space is not live.
pub fn remove_file(w: Ws, id: u64, i: usize) -> bool {
    let name = w.spaces.with_untracked(|v| v.iter().find(|s| s.id == id).map(|s| s.space.name.clone())).unwrap_or_default();
    let Some(gone) = with_space(id, |ls| ls.remove(i)).flatten() else { return false };
    tick_space(w, id, true);
    // The file was shown alone, or the files after it moved up: the whole space shows.
    if w.file.with_untracked(|f| f.as_ref().is_some_and(|f| f.id == id && f.part.is_some())) {
        let sp = w.spaces.with_untracked(|v| v.iter().find(|s| s.id == id).cloned());
        w.activate(sp);
    }
    let device = device_of(w, id).unwrap_or_default();
    w.say(format!("Removed {gone} from {name} — it is no longer followed; the file on {device} is unchanged"));
    true
}

pub fn clear(w: Ws) {
    let name = w.space_name();
    let mut freed = 0;
    if on_shown(w, |ls| freed = ls.clear()) {
        w.selected.set(None);
        w.marks.lines.set(Vec::new());
        let device = shown(w).and_then(|(_, _, i)| i.files.first().map(|f| f.device.clone())).unwrap_or_default();
        w.say(format!("Cleared {name} — {} lines freed; the file{} on {device} unchanged", held::grouped(freed), if shown(w).is_some_and(|(_, _, i)| i.files.len() > 1) { "s are" } else { " is" }));
    }
}

/// Load more: `n` older lines (None: the Load More Step) of each Remote File.
pub fn load_more(w: Ws, n: Option<usize>) {
    let mut r = (0, 0);
    let name = w.space_name();
    if !on_shown(w, |ls| r = ls.load_more(n)) {
        return;
    }
    let step = n.unwrap_or(limits(w).step);
    match r {
        (0, 0) => w.say(format!("{name}: nothing older to read")),
        (0, _) => w.say(format!("{name} holds the Full Read Limit — Open in full reads the whole file")),
        _ => w.say(format!("Loading {} older lines of {name}", held::grouped(step))),
    }
}

pub fn cancel_load(w: Ws) {
    on_shown(w, |ls| ls.cancel_load());
}

pub fn back_to_window(w: Ws) {
    let window = limits(w).window;
    let devs = w.dev;
    let follow = move |f: &LiveFile| devs.get(&f.device).and_then(|d| device::remote().follow(&d, &f.what, window).ok());
    if on_shown(w, |ls| ls.back_to_window(follow)) {
        w.say(format!("Back to the Live Window: the newest {} lines are kept", held::grouped(window)));
    }
}

pub fn retry(w: Ws) {
    on_shown(w, |ls| ls.retry());
}

/// Download (a Remote File's Open in full): the whole file is read into a
/// copy on this computer, which opens as a new Static Log Space.
pub fn download(w: Ws, device: String, path: String) {
    let Some(d) = w.dev.get(&device) else { return };
    let base = path.rsplit('/').next().unwrap_or(&path).to_string();
    let local = downloads_dir().join(&base);
    w.say(format!("Reading all of {device}:{path} into a copy…"));
    w.root.run(|| {
        spawn(async move {
            let l2 = local.clone();
            let r = blocking(move || device::remote().download(&d, &path, &l2, &|_, _| {})).await.unwrap_or_else(|e| Err(e.to_string()));
            match r {
                Ok(()) => w.open_space(vec![local], None),
                Err(e) => w.say(format!("Could not read {base}: {e}")),
            }
        })
    });
}

/// Save output as .log…: what a Remote Command printed, held now, to a file.
pub fn save_output(w: Ws, file: usize) {
    let Some((id, _, _)) = shown(w) else { return };
    let Some((name, bytes)) = with_space(id, |ls| ls.files.get(file).map(|f| (f.name.clone(), f.bytes()))).flatten() else { return };
    let to = downloads_dir().join(format!("{name}.log"));
    let r = std::fs::create_dir_all(downloads_dir()).and_then(|_| std::fs::write(&to, bytes));
    match r {
        Ok(()) => w.say(format!("Saved the output of {name} to {}", crate::picker::tilde(&to))),
        Err(e) => w.say(format!("Could not save {name}: {e}")),
    }
}

/// Where downloads go: `$LOG_NSH_DOWNLOAD_DIR`, else `~/Downloads`.
fn downloads_dir() -> std::path::PathBuf {
    if let Some(d) = std::env::var_os("LOG_NSH_DOWNLOAD_DIR") {
        return d.into();
    }
    log_core::workspace::session::home_dir().unwrap_or_default().join("Downloads")
}

/// The view moved: Follow is on while its newest row shows; back there, the count of new rows goes.
pub fn viewed(w: Ws, last: Option<usize>) {
    let n = w.line_count();
    let at_end = n == 0 || last.is_some_and(|l| l + 1 >= n);
    if w.live.at_end.get_untracked() != at_end {
        w.live.at_end.set(at_end);
    }
    if at_end && w.live.unseen.get_untracked() != 0 {
        w.live.unseen.set(0);
    }
}

/// Follow: back to the newest row, and stay there.
pub fn follow_end(w: Ws) {
    w.list.scroll_to_end(false);
    w.live.at_end.set(true);
    w.live.unseen.set(0);
}

/// Called once by the root component: the Live commands and the picker's Device listing.
pub fn install(w: Ws) {
    register(w);
    picker::install(w);
    crate::terminal::set_growth(growth_of);
}

/// What the Terminal counts after a command on a Live Log Space: the lines
/// that came since it ran, wherever they sit in the merged view.
struct LiveGrowth {
    id: u64,
    part: Option<usize>,
    marks: RefCell<Vec<i64>>,
}

impl crate::terminal::Growth for LiveGrowth {
    fn mark(&self) -> usize {
        *self.marks.borrow_mut() = with_space(self.id, |s| s.files.iter().map(|f| f.next_seq()).collect()).unwrap_or_default();
        0
    }
    fn since(&self, _mark: usize) -> Vec<usize> {
        let marks = self.marks.borrow().clone();
        with_space(self.id, |s| s.new_rows(&marks, self.part)).unwrap_or_default()
    }
}

fn growth_of(sp: &SharedSpace) -> Option<Box<dyn crate::terminal::Growth>> {
    SPACES.with(|s| s.borrow().contains_key(&sp.id)).then(|| Box::new(LiveGrowth { id: sp.id, part: sp.part, marks: RefCell::new(Vec::new()) }) as Box<dyn crate::terminal::Growth>)
}

/// The Live commands of the Command Palette (Pause/Resume, Clear, Load more, Follow).
pub fn register(w: Ws) {
    use crate::palette_ui::Command;
    use log_core::keymap::Command as K;
    w.palette.add(Command { id: "live.pause", group: "Live", title: "Pause / Resume", key: "", keymap: Some(K::TogglePause), log_only: true, on: Some(is_paused), run: toggle_pause });
    w.palette.add(Command { id: "live.clear", group: "Live", title: "Clear", key: "", keymap: None, log_only: true, on: None, run: clear });
    w.palette.add(Command { id: "live.load_more", group: "Live", title: "Load more", key: "", keymap: None, log_only: true, on: None, run: |w| load_more(w, None) });
    w.palette.add(Command { id: "live.follow", group: "Live", title: "Follow newest lines", key: "", keymap: Some(K::ToggleFollow), log_only: true, on: None, run: follow_end });
    w.palette.add(Command { id: "live.follow_other", group: "Live", title: "Follow other files…", key: "", keymap: None, log_only: true, on: None, run: follow_other });
}

/// Follow other files…: the Open picker on the Device of the space shown, to type paths or globs; they join this space.
pub fn follow_other(w: Ws) {
    let Some((id, _, info)) = shown(w) else { return };
    let Some(device) = info.files.first().map(|f| f.device.clone()) else { return };
    w.open_picker();
    w.pk_q.set(format!("{device}:"));
    w.live.pk.into.set(Some(id));
}
