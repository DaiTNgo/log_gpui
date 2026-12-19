//! Live Log Spaces: files followed on a Device as they grow (and Remote
//! Commands, whose output is the log). Each one is a tab like a Static Log
//! Space, its files merged by timestamp; new lines are added at the end of
//! the view, which stays at the bottom until the user scrolls up.
//!
//! The lines come from a source per file (`device::Remote::follow`: log_core's
//! `RemoteFileSource` / `RemoteCommandSource` over SSH, a fake in tests).
//! A pump takes what they sent every [`TICK`], and the space shown gets a new
//! build with the new rows at its end (`held`), so Search, Filter and the
//! rest see the lines as they come. The pump (taking the batches, indexing
//! the new bytes, trimming the Live Window) and the build run on a worker
//! thread; the UI thread only takes in the finished build and the status.
//!
//! The log tab's top bar has Pause and Clear while the tab is live, and the
//! ⋯ menu Load more and Download (a Remote File) or Save output (a Remote
//! Command). Breaks show above rows: older lines that left the Live Window
//! (with Load more), a cleared file, a rotated file, a lost connection.

pub mod android;
pub mod browser;
pub mod call;
pub mod edit;
pub mod held;
pub mod logcat_advanced_ui;
pub mod logcat_edit;
pub mod new_lines;
pub mod picker;
pub mod sources;
pub mod terminal;
pub mod terminal_ui;
pub mod ui;
pub mod watch;

// What live-tab-watch groups 2, 4 and 5 build on (the tab's sign, Agent Tabs).
#[allow(unused_imports)]
pub use watch::{Reason, WATCH_FULL, WATCH_MAX, can_watch, has_command, is_watched, new_errors, reads_hidden, reads_now, set_watch, tab_name, toggle_watch, watch_full, watch_of};
pub use new_lines::has_new_lines;

use crate::cmd_ctx::Ctx;
use crate::device::{self, Follow};
use crate::os_words::{LOCAL_DEVICE, shown_device_here, shown_source_here};
use crate::saved::{SourceSpec, SpaceEntry, SpaceKind, ViewState};
use crate::state::*;
use held::{Limits, LiveFile, LiveSpace, Prepared, Top};
use log_core::row_order::RowOrder;
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How often the sources are read.
pub const TICK: Duration = Duration::from_millis(150);

/// A Live Log Space, shared with the worker that pumps and builds it.
type Shared = Arc<Mutex<LiveSpace>>;

fn lock(ls: &Shared) -> MutexGuard<'_, LiveSpace> {
    ls.lock().unwrap_or_else(|e| e.into_inner())
}

thread_local! {
    /// The Live Log Spaces, by space id (the UI thread keeps them; a worker
    /// locks one while it pumps and builds it).
    static SPACES: RefCell<HashMap<u64, Shared>> = RefCell::new(HashMap::new());
    /// The spaces a worker pumps now: the next tick passes them over.
    static BUSY: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
    /// Each Live Log Space's count of stops: a Live Glob watch started
    /// before the last stop ends (the space may be live again since).
    static STOPS: RefCell<HashMap<u64, u64>> = RefCell::new(HashMap::new());
    /// The Bookmarks of each Dormant Live Log Space whose lines stay in its
    /// Remote Caches (decision 7), as they were anchored when it went
    /// Dormant: put back on their rows by its first build when it wakes.
    static SLEEPING_MARKS: RefCell<HashMap<u64, Vec<Anchored>>> = RefCell::new(HashMap::new());
    /// Ticks since the window started, to keep the latest URL of each Browser Console tab now and then.
    static SYNC_TICKS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// How many times the Live Log Space `id` stopped reading.
pub(crate) fn stops(id: u64) -> u64 {
    STOPS.with(|s| s.borrow().get(&id).copied().unwrap_or(0))
}

fn shared(id: u64) -> Option<Shared> {
    SPACES.with(|s| s.borrow().get(&id).cloned())
}

/// Changes the Live Log Space `id` on the UI thread: a build a worker
/// prepared before is not taken in.
fn with_space<T>(id: u64, f: impl FnOnce(&mut LiveSpace) -> T) -> Option<T> {
    let ls = shared(id)?;
    let mut ls = lock(&ls);
    ls.version += 1;
    Some(f(&mut ls))
}

/// Changes what the Live Log Space `id` shows of its files' sign-ins only:
/// not what a build is made of.
fn sign_ins<T>(id: u64, f: impl FnOnce(&mut LiveSpace) -> T) -> Option<T> {
    let ls = shared(id)?;
    let mut ls = lock(&ls);
    Some(f(&mut ls))
}

/// Reads the Live Log Space `id`.
fn read_space<T>(id: u64, f: impl FnOnce(&LiveSpace) -> T) -> Option<T> {
    let ls = shared(id)?;
    let ls = lock(&ls);
    Some(f(&ls))
}

/// The Device of the file row `row` of the Live Log Space `id` is from (of
/// file `part` alone, when the tab shows one file): None when it is no Live
/// Log Space, the row is not in its last build, or its file was removed.
/// A file of this Mac gives [`crate::os_words::LOCAL_DEVICE`].
pub(crate) fn device_of_row(id: u64, row: usize, part: Option<usize>) -> Option<String> {
    read_space(id, |ls| {
        let (i, _, _) = ls.line_at(row, part)?;
        ls.files.get(i).map(|f| f.device.clone())
    })
    .flatten()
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
    /// What its source says about the connection (`status` is its text).
    pub state: log_core::live::SourceStatus,
    pub top: Top,
    /// Lost since, the next try, and the seconds until it.
    pub lost: Option<(String, u32, u64)>,
    /// Why the last try to connect failed, while it is lost.
    pub why: Option<String>,
    pub held: usize,
    /// New lines with a LEVEL of ERROR or above since it was followed
    /// (`held::LiveFile::errors`).
    pub errors: u64,
    /// The Clock Offset its rows have now, in milliseconds: its Device's, or
    /// 0 while "Giờ như trong file" is on (`held::LiveSpace::offset_for_row`).
    pub offset_ms: i64,
    /// Its lines have no time of their own: each shows the time the app read
    /// it (Arrival Time), in muted italics.
    pub arrival: bool,
    /// A Logcat of apps: its running processes, `(pid, full name)` by pid
    /// (`held::LiveFile::processes`).
    pub processes: Vec<(u32, String)>,
    /// A Log Terminal: where its shell stands, for the panel and the button.
    pub terminal: Option<log_core::terminal::TerminalState>,
}

/// What a Live Log Space shows, for the top bar, the Breaks and the status bar.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Info {
    pub paused: Option<String>,
    pub waiting: usize,
    pub files: Vec<FileInfo>,
    /// The Clock Offset of each Device (this computer's files under
    /// [`LOCAL_DEVICE`]) the Log Space follows files on, as set (also while
    /// `raw_time` is on), and "Giờ như trong file" (Sources).
    pub offsets: Vec<(String, i64)>,
    pub raw_time: bool,
    /// How its rows are ordered ([`held::LiveSpace::order`]); None until it is known.
    /// Clock Offsets and "Giờ như trong file" show and apply in Time only.
    pub order: Option<RowOrder>,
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
    /// The first and last row the Main View shows (as it last said): what a
    /// build keeps in place while Follow is off (live-keep-place). Read untracked.
    pub view_rows: Signal<Option<(usize, usize)>>,
    pub pk: picker::PkState,
    /// "Android devices" in the Open picker.
    pub android: android::AndroidState,
    /// Edit… on a Logcat.
    pub logcat_edit: logcat_edit::LogcatEdit,
    /// Edit… on a Remote File or a Live Glob.
    pub edit: edit::EditState,
    running: Signal<bool>,
    /// The Device being signed in to, and who asked for it: its questions
    /// (password, host key) show as a dialog over the window while it asks. The
    /// dialog belongs to its owner and goes with it ([`install_sign_in_owner`]).
    pub signin: Signal<Option<SignIn>>,
    /// For each tab (its Log Space, file and View), the ERROR lines its Log
    /// Space had when it last showed or was left (`watch::new_errors`).
    pub(crate) seen: Signal<HashMap<(u64, Option<usize>, ViewId), u64>>,
    /// The Live Log Spaces whose tabs show the New Lines Sign: their files
    /// changed since they were left (`new_lines`).
    pub(crate) new_lines: Signal<HashSet<u64>>,
    /// The Sources panel of the log tab's top bar (`sources`).
    pub sources: sources::SourcesState,
    /// The Log Terminal's panel and button (`terminal_ui`).
    pub terminal: terminal_ui::TerminalUi,
}

impl Default for Live {
    fn default() -> Self {
        Self::new()
    }
}

impl Live {
    pub fn new() -> Self {
        Live { info: signal(HashMap::new()), at_end: signal(true), unseen: signal(0), view_rows: signal(None), pk: picker::PkState::new(), android: android::AndroidState::new(), logcat_edit: logcat_edit::LogcatEdit::new(), edit: edit::EditState::new(), running: signal(false), signin: signal(None), seen: signal(HashMap::new()), new_lines: signal(HashSet::new()), sources: sources::SourcesState::new(), terminal: terminal_ui::TerminalUi::new() }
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
    let (id, part) = w.view_key_tracked()?;
    w.live.info.with(|m| m.get(&id).cloned()).map(|i| (id, part, i))
}

/// The Devices a Live Log Space follows files on (a Log Space follows several,
/// `multi-device-live-space`), each once, in the order its files first name
/// them; its files on this computer are [`LOCAL_DEVICE`].
pub fn devices_of(w: Ws, id: u64) -> Vec<String> {
    w.live.info.with(|m| m.get(&id).map(|i| crate::live_sources::distinct(&i.files.iter().map(|f| f.device.clone()).collect::<Vec<_>>())).unwrap_or_default())
}

/// Whether the Live Log Space `id` follows something on the Device `device`.
pub fn follows_on(w: Ws, id: u64, device: &str) -> bool {
    w.live.info.with(|m| m.get(&id).is_some_and(|i| i.files.iter().any(|f| f.device == device)))
}

/// Each Device a Live Log Space follows files on, in the order its files
/// first name them, with how its connection stands: the worst of its files'
/// states (a sign-in or an error it waits on, Disconnected, Reconnecting,
/// Connecting), else Live. A file that waits for its file, ran out or is Gone
/// says nothing of the connection. One Device dropping does not touch another's
/// state: each Device has its own connection (the hub shares one per Device).
pub fn device_states_of(info: &Info) -> Vec<(String, log_core::live::SourceStatus)> {
    use log_core::live::SourceStatus as S;
    // How much a state needs attention: the worst one stands for its Device.
    fn rank(s: &S) -> u8 {
        match s {
            S::NeedsSecret | S::AuthFailed | S::SignInRequired(_) | S::Error(_) => 4,
            S::Disconnected => 3,
            S::Reconnecting => 2,
            S::Connecting => 1,
            S::Live | S::WaitingForFile | S::Exited(_) | S::Gone | S::Utf16 => 0,
        }
    }
    let mut out: Vec<(String, S)> = Vec::new();
    for f in &info.files {
        // A file lost shows as Reconnecting whatever its last status says.
        let state = if f.lost.is_some() { S::Reconnecting } else { f.state.clone() };
        match out.iter_mut().find(|(d, _)| *d == f.device) {
            Some((_, s)) => {
                let better = rank(&state) > rank(s) || (rank(&state) == 0 && rank(s) == 0 && state == S::Live);
                if better {
                    *s = state;
                }
            }
            None => out.push((f.device.clone(), state)),
        }
    }
    out
}

/// The Devices of `info` whose connection is lost, in order, with the
/// least of its tries and the seconds to the next one (for "Reconnecting
/// prod-2 · try 3 in 4 s"). Only a lost Device's files: the others read on.
pub fn lost_devices(info: &Info) -> Vec<(String, u32, u64)> {
    let mut out: Vec<(String, u32, u64)> = Vec::new();
    for f in &info.files {
        let Some((_, tries, secs)) = f.lost.clone() else { continue };
        match out.iter_mut().find(|(d, _, _)| *d == f.device) {
            Some((_, t, s)) => {
                *t = (*t).min(tries);
                *s = (*s).min(secs);
            }
            None => out.push((f.device.clone(), tries, secs)),
        }
    }
    out
}

/// The paths a Live Log Space follows on the Device `device` (not its
/// commands): the same path on another Device is another file.
pub fn followed_files_on(w: Ws, id: u64, device: &str) -> Vec<String> {
    w.live.info.with_untracked(|m| {
        m.get(&id)
            .map(|i| i.files.iter().filter(|f| f.device == device).filter_map(|f| if let Follow::File(p) = &f.what { Some(p.clone()) } else { None }).collect())
            .unwrap_or_default()
    })
}

/// A Device the user is asked to sign in to (the dialog of [`ui::sign_in_overlay`]), and why.
#[derive(Clone, Debug, PartialEq)]
pub struct SignIn {
    pub device: String,
    pub owner: SignInOwner,
}

/// Who needs the sign-in: the dialog lasts as long as its owner does.
#[derive(Clone, Debug, PartialEq)]
pub enum SignInOwner {
    /// A Live Log Space (its id) that reads a file on the Device: it ends when the space stops reading.
    Space(u64),
    /// A Reload of copies on the Device: it ends the question itself (`devices::when_connected`).
    Reload,
}

pub fn is_live(w: Ws, id: u64) -> bool {
    w.live.info.with(|m| m.contains_key(&id))
}

/// Whether a file of `info` waits to reconnect: it lost its connection, its
/// Device needs a sign-in, or a browser cannot be used. The same files
/// `Reconnect` (`retry_space`) tries at once.
pub fn waits_to_reconnect(info: &Info) -> bool {
    use log_core::live::SourceStatus as S;
    info.files.iter().any(|f| {
        f.lost.is_some()
            || matches!(&f.state, S::NeedsSecret | S::AuthFailed | S::SignInRequired(_))
            || matches!(&f.state, S::Error(e) if e.contains("Host key not trusted"))
            || (f.what.is_browser() && matches!(f.state, S::Error(_)))
    })
}

/// Whether the Live Log Space `id` has a file that waits to reconnect (the
/// "Reconnect" item of its menus shows then).
pub fn can_reconnect(w: Ws, id: u64) -> bool {
    w.live.info.with(|m| m.get(&id).is_some_and(waits_to_reconnect))
}

/// What the Log Spaces sidebar shows of a Live Log Space.
pub struct SidebarInfo {
    /// `paused`, `3/4` files live, or nothing while every file is live.
    pub state: String,
    pub tooltip: String,
    /// Each file's Device.
    pub devices: Vec<String>,
    /// Each file: its lines have no time of their own, so each shows the
    /// time the app read it (the "Arrival time" flag).
    pub arrival: Vec<bool>,
}

pub fn sidebar(w: Ws, id: u64) -> Option<SidebarInfo> {
    let info = w.live.info.with(|m| m.get(&id).cloned())?;
    let total = info.files.len();
    let live = info.files.iter().filter(|f| f.live).count();
    let mut devices: Vec<String> = info.files.iter().map(|f| f.device.clone()).collect();
    // Nothing while every file is live: the green dot says it.
    let state = if info.paused.is_some() { "paused".to_string() } else if live < total { format!("{live}/{total}") } else { String::new() };
    let tooltip = match info.files.as_slice() {
        [one] => one.label.clone(),
        fs => {
            // A Log Space follows several Devices: each named once, wherever its files are in the list.
            let on = crate::live_sources::distinct(&devices.iter().map(|d| shown_device_here(d)).collect::<Vec<_>>());
            format!("Live Log Space · {} files on {}", fs.len(), on.join(", "))
        }
    };
    devices.truncate(total);
    // A Stopped Live Glob adds no new files: the tooltip says so (its files read on).
    let stopped: Vec<String> = edit::globs(w, id).into_iter().filter(|g| g.stopped).map(|g| g.pat()).collect();
    let tooltip = if stopped.is_empty() { tooltip } else { format!("{tooltip} · stopped watching {}", stopped.join(", ")) };
    let arrival = info.files.iter().map(|f| f.arrival).collect();
    Some(SidebarInfo { state, tooltip, devices, arrival })
}

/// The Live Log Spaces, by id and name (for "Follow … in").
pub fn spaces(w: Ws) -> Vec<(u64, String)> {
    let ids: Vec<u64> = w.live.info.with(|m| m.keys().copied().collect());
    w.spaces.with(|v| v.iter().filter(|e| ids.contains(&e.id)).map(|e| (e.id, e.name.clone())).collect())
}

/// Follows `what` on the Device `device` in the Live Log Space `into`, or
/// in a new one called `name` (None: the Device's name, numbered if taken).
pub fn follow(w: Ws, device: &str, what: Vec<Follow>, into: Option<u64>, name: Option<String>) {
    follow_since(w, device, what, into, name, None);
}

/// As [`follow`], reading each file from its Starting Time `start` (a span
/// such as `1h`, or a time; None: its newest lines).
pub fn follow_since(w: Ws, device: &str, what: Vec<Follow>, into: Option<u64>, name: Option<String>, start: Option<String>) {
    let start = start.filter(|t| !t.trim().is_empty());
    follow_with(w, device, what.into_iter().map(|f| (f, start.clone())).collect(), into, name, true);
}

/// [`follow`], each file read from its Starting Time (None: its last
/// lines). `keep`: the Log Space keeps them in its sources, to follow them
/// again when it opens again; files a Live Glob brought are not kept so
/// (the glob keeps them, [`edit::keep_glob_files`]: it finds what matches
/// then, so a Gone file does not come back). The
/// space's id, if it follows something now. Files of [`LOCAL_DEVICE`] (no
/// Device of that name) are followed on this computer.
pub(crate) fn follow_with(w: Ws, device: &str, what: Vec<(Follow, Option<String>)>, into: Option<u64>, name: Option<String>, keep: bool) -> Option<u64> {
    if what.is_empty() {
        return None;
    }
    let window = limits(w).window;
    let Some(d) = w.dev.get(device) else {
        if device == LOCAL_DEVICE {
            return follow_open(w, LOCAL_DEVICE, what, into, name, Vec::new(), keep, move |f, _| local_source(f, window));
        }
        w.say(format!("No Device called {device}"));
        return None;
    };
    let on = d.name.clone();
    follow_open(w, &on, what, into, name, Vec::new(), keep, move |f, start| device::remote().follow_from(&d, f, window, start, None))
}

/// Follows files of this computer as they grow, in the Live Log Space `into`
/// (one that follows this computer) or a new one called `name`; `names` are
/// the files' names, in the order of `paths`.
pub fn follow_local(w: Ws, paths: Vec<std::path::PathBuf>, into: Option<u64>, name: Option<String>, names: Vec<String>) {
    let window = limits(w).window;
    let what = paths.iter().map(|p| (Follow::File(p.display().to_string()), None)).collect();
    follow_open(w, LOCAL_DEVICE, what, into, name, names, true, move |f, _| local_source(f, window));
}

/// A file of this computer followed as it grows, from about its last `window` lines.
fn local_source(f: &Follow, window: usize) -> Result<log_core::live::SourceHandle, String> {
    use log_core::live::LineSource;
    match f {
        Follow::File(p) => Ok(log_core::live::LocalFileSource::new(p, tail_offset(std::path::Path::new(p), window)).spawn()),
        Follow::Command(_) | Follow::Logcat(_) => Err(format!("{} runs no commands as a log", crate::os_words::this_computer_here())),
        // Started by `terminal::make`, with its link.
        Follow::Terminal => Err("A Log Terminal is made with Terminal…".to_string()),
        Follow::Tab(_) | Follow::UrlPattern(_) => Err(format!("{} has no browser to read: tabs are read from a Device Browser", crate::os_words::this_computer_here())),
    }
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

/// The Live Log Space that `what` joins: `into`, or a new one called `name`;
/// `names` are the files' names (in the order of `what`). `open` starts
/// reading one of them from its Starting Time. The space's id, if it
/// follows something now.
#[allow(clippy::too_many_arguments)]
fn follow_open(
    w: Ws,
    device: &str,
    what: Vec<(Follow, Option<String>)>,
    into: Option<u64>,
    name: Option<String>,
    names: Vec<String>,
    keep: bool,
    open: impl Fn(&Follow, Option<&str>) -> Result<log_core::live::SourceHandle, String>,
) -> Option<u64> {
    if what.is_empty() {
        return None;
    }
    let lim = limits(w);
    let followed_terminal = what.iter().any(|(f, _)| *f == Follow::Terminal);
    let into = into.filter(|id| is_live(w, *id) || closed_live(w, *id));
    // A Live Log Space follows files on any Device, this computer's included
    // (multi-device-live-space): nothing says another Device's files cannot join it.
    let id = into.unwrap_or_else(|| {
        let id = w.next_id.get_untracked();
        w.next_id.set(id + 1);
        id
    });
    let space_name = match into {
        Some(id) => w.name_of(id).unwrap_or_default(),
        None => name.unwrap_or_else(|| crate::space::numbered(&shown_device_here(device), &w.names_taken())),
    };
    let lib = crate::formats::library();
    let mut added = Vec::new();
    let mut followed = Vec::new();
    let mut failed = Vec::new();
    let mut names = names.into_iter();
    SPACES.with(|s| {
        let mut s = s.borrow_mut();
        // Its own Log Format as kept, when it opens again (ADR-0022).
        let (kept, kept_files) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| (e.format.clone(), e.live_file_formats.clone())).unwrap_or_default());
        // Its Clock Offsets and "Giờ như trong file", as kept.
        let (kept_offsets, kept_raw) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| (e.clock_offsets.clone(), e.raw_time)).unwrap_or_default());
        // Its Row Order, as kept.
        let kept_order = kept_row_order(w, id);
        let shared = s.entry(id).or_insert_with(|| {
            let mut ls = LiveSpace::new(space_name.clone(), lim);
            ls.format = kept;
            ls.source_formats = kept_files;
            ls.load_clock(kept_offsets, kept_raw);
            ls.load_order(kept_order);
            ls.set_listed(kept_file_order(w, id));
            Arc::new(Mutex::new(ls))
        });
        let mut guard = lock(shared);
        let ls = &mut *guard;
        // The names in use, each with the Device (as shown) its file is on: a
        // name taken by another Device's file gets this one's `file@Device`.
        let on = shown_device_here(device);
        let mut taken: Vec<(String, String)> = ls.files.iter().map(|x| (x.name.clone(), shown_device_here(&x.device))).collect();
        let mut joining = Vec::new();
        for (f, start) in what {
            let given = names.next().filter(|n| !n.trim().is_empty());
            let base = match &f {
                Follow::File(p) => p.rsplit(['/', '\\']).next().unwrap_or(p).to_string(),
                Follow::Command(c) => command_name(c),
                Follow::Tab(url) => crate::device::browser_url::host_path(url),
                Follow::UrlPattern(p) => crate::device::browser_url::pattern_text(p),
                Follow::Logcat(spec) => spec.name("").trim_start_matches(':').to_string(),
                Follow::Terminal => "Terminal".to_string(),
            };
            // A file already followed here is not followed twice.
            if ls.follows(device, &f) || joining.iter().any(|x: &LiveFile| x.what == f) {
                continue;
            }
            match open(&f, start.as_deref()) {
                Ok(handle) => {
                    let name = given.unwrap_or_else(|| crate::live_sources::suggest_name(&base, &on, &taken));
                    let own = own_format(&lib, &f, &base);
                    let options = crate::formats::options_of(own.as_ref());
                    if keep {
                        followed.push(source_of(device, &f, start));
                    }
                    taken.push((name.clone(), on.clone()));
                    let mut file = LiveFile::new(name.clone(), device.to_string(), f.clone(), handle, options, lim.window).with_own(own);
                    if f == Follow::Terminal
                        && let Some(link) = terminal::take_link()
                    {
                        file = file.with_terminal(link);
                    }
                    joining.push(cached(file, id, lim.window));
                    added.push(name);
                }
                Err(e) => failed.push(format!("{base}: {e}")),
            }
        }
        ls.join(joining, keep);
        let empty = ls.files.is_empty();
        drop(guard);
        if empty {
            s.remove(&id);
        }
    });
    if !failed.is_empty() {
        log::warn!("follow live files failed: {} (Device {device}): {}", failed.len(), failed.join(", "));
        w.say(format!("Could not follow {}", failed.join(", ")));
    }
    if added.is_empty() {
        return is_live(w, id).then_some(id);
    }
    log::info!("opened Live Log Space {id} \"{space_name}\": following {} sources on {device}", added.len());
    // The Log Space keeps how to follow its files again.
    keep_sources(w, id, &space_name, followed);
    start(w);
    // The tab shows at once (its lines come with the next pump); not for
    // an agent's Agent Tab (`state::quietly`).
    tick_space(w, id, true);
    if let Some(sp) = w.loaded_space_untracked(id).filter(|_| !crate::state::is_quiet()) {
        w.activate(Some(sp));
        w.list.scroll_to_end(false);
        w.live.at_end.set(true);
        w.live.unseen.set(0);
    }
    // A Log Terminal says nothing: its panel opens, and that is the answer.
    if !followed_terminal {
        let into_text = if into.is_some() { space_name.clone() } else { format!("a new Live Log Space “{space_name}”") };
        w.say(format!("Following {} of {} in {into_text}", added.join(", "), shown_device_here(device)));
    }
    Some(id)
}

/// Where the Remote Caches of this run of the app are (decision 3):
/// `remote-cache/run-<pid>` in the cache folder. A second window of the same
/// process (each headless test app) has its own, `run-<pid>.<n>`, so two
/// never hold one cache.
pub fn cache_root() -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    thread_local! {
        static RUN: u32 = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let run = match RUN.with(|r| *r) {
        0 => format!("run-{}", std::process::id()),
        n => format!("run-{}.{n}", std::process::id()),
    };
    log_core::remote::cache::root_in(&crate::picker::cache_dir()).join(run)
}

/// The folder of the Remote Caches of the Live Log Space `id`.
pub fn space_cache_dir(id: u64) -> std::path::PathBuf {
    cache_root().join(id.to_string())
}

/// Removes every Remote Cache of the Live Log Space `id`, then its folder.
/// One that is still open (held by its lock) stays.
fn remove_space_caches(id: u64) {
    remove_caches_in(&space_cache_dir(id));
}

/// Removes every Remote Cache folder in `dir` (a Live Log Space's), then
/// `dir` when it is left empty.
fn remove_caches_in(dir: &std::path::Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = entry.path();
        if p.is_dir()
            && let Err(e) = log_core::remote::cache::remove(&p)
        {
            log::warn!("Remote Cache not removed: {} ({e})", p.display());
        }
    }
    let _ = std::fs::remove_dir(dir);
}

/// At start, before a tab is read: the Remote Caches of earlier runs of the
/// app (one that crashed leaves them) go; a cache another running app holds
/// stays (decision 3). Returns how many runs' folders went.
pub fn sweep_old_runs() -> usize {
    let root = log_core::remote::cache::root_in(&crate::picker::cache_dir());
    let pid = std::process::id();
    let (ours, ours_more) = (format!("run-{pid}"), format!("run-{pid}."));
    let mut gone = 0;
    for run in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let name = run.file_name().to_string_lossy().to_string();
        if !name.starts_with("run-") || name == ours || name.starts_with(&ours_more) || !run.path().is_dir() {
            continue;
        }
        for space in std::fs::read_dir(run.path()).into_iter().flatten().flatten() {
            remove_caches_in(&space.path());
        }
        if std::fs::remove_dir(run.path()).is_ok() {
            gone += 1;
        }
    }
    if gone > 0 {
        log::info!("removed the Remote Caches of {gone} earlier runs");
    }
    gone
}

/// The links of every Log Terminal read now (quitting stops them all).
pub(crate) fn all_terminal_links() -> Vec<log_core::terminal::TerminalLink> {
    SPACES.with(|s| s.borrow().values().flat_map(|ls| lock(ls).files.iter().filter_map(|f| f.terminal.clone()).collect::<Vec<_>>()).collect())
}

/// The app quits: every Remote Cache of this run closes and goes.
pub fn quit_caches() {
    // The shells and what they run end first, at once and without a question.
    terminal::quit();
    SPACES.with(|s| {
        for ls in s.borrow().values() {
            lock(ls).files.clear();
        }
    });
    let root = cache_root();
    for space in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        remove_caches_in(&space.path());
    }
    let _ = std::fs::remove_dir(&root);
}

/// `f` keeps its lines on disk in a Remote Cache of the Live Log Space `id`
/// when it is a Remote File or a Remote Command (decision 3): a segment every
/// tenth of the Live Window. Any other file keeps them in memory.
pub(crate) fn cached(f: LiveFile, id: u64, window: usize) -> LiveFile {
    use log_core::remote::cache::{CacheTarget, dir_for};
    if f.device == LOCAL_DEVICE && f.what != Follow::Terminal {
        return f;
    }
    let target = match &f.what {
        Follow::File(p) => CacheTarget::File { path: format!("{}\0{p}", f.device) },
        Follow::Command(c) => CacheTarget::Command { command: format!("{}\0${c}", f.device) },
        // The lines of a Log Terminal stay on disk for this run of the app only, as every Remote Cache does.
        Follow::Terminal => CacheTarget::Command { command: format!("{}\0$terminal", f.device) },
        _ => return f,
    };
    let server = id.to_string();
    let dir = dir_for(&cache_root(), &server, &target);
    f.with_cache(&dir, target, &server, window / 10)
}

/// A Live Log Space no tab reads now: Follow into it follows again under its id.
fn closed_live(w: Ws, id: u64) -> bool {
    w.spaces.with_untracked(|v| v.iter().any(|e| e.id == id && e.kind == SpaceKind::Live && e.loaded.is_none()))
}

/// How a file followed on `device` (from `start`) is followed again.
fn source_of(device: &str, f: &Follow, start: Option<String>) -> SourceSpec {
    match f {
        Follow::File(p) => SourceSpec::RemoteFile { device: device.to_string(), path: p.clone(), starting_time: start },
        Follow::Command(c) => SourceSpec::RemoteCommand { device: device.to_string(), command: c.clone() },
        Follow::Tab(url) => SourceSpec::BrowserTab { device: device.to_string(), url: url.clone(), last_url: url.clone() },
        Follow::UrlPattern(p) => SourceSpec::UrlPattern { device: device.to_string(), pattern: p.clone() },
        Follow::Logcat(spec) => SourceSpec::Logcat { device: device.to_string(), buffers: spec.buffers.clone(), packages: spec.apps(), advanced: spec.advanced.clone() },
        Follow::Terminal => SourceSpec::Terminal { pins: Default::default(), folder: None },
    }
}

/// Whether the source `s` follows `f` on `device` (whatever its Starting Time).
fn is_source_of(s: &SourceSpec, device: &str, f: &Follow) -> bool {
    match (s, f) {
        (SourceSpec::RemoteFile { device: d, path, .. }, Follow::File(p)) => d == device && path == p,
        (SourceSpec::RemoteCommand { device: d, command }, Follow::Command(c)) => d == device && command == c,
        (SourceSpec::BrowserTab { device: d, url, .. }, Follow::Tab(u)) => d == device && url == u,
        (SourceSpec::UrlPattern { device: d, pattern }, Follow::UrlPattern(p)) => d == device && pattern == p,
        (SourceSpec::Logcat { device: d, buffers, packages, advanced }, Follow::Logcat(spec)) => d == device && *buffers == spec.buffers && *packages == spec.apps() && *advanced == spec.advanced,
        (SourceSpec::Terminal { .. }, Follow::Terminal) => true,
        _ => false,
    }
}

/// Adds `sources` to the Live Log Space `id` (made, called `name`, if there is none).
pub fn keep_sources(w: Ws, id: u64, name: &str, sources: Vec<SourceSpec>) {
    let fresh = ViewState::for_new(w);
    w.spaces.update(|v| {
        let at = match v.iter().position(|e| e.id == id) {
            Some(i) => i,
            None => {
                // Read later: its Highlights start on the ★ of the format it reads with then.
                crate::hl_ui::mark_fresh(id);
                v.push(SpaceEntry::new(id, name.to_string(), SpaceKind::Live, fresh));
                v.len() - 1
            }
        };
        for s in sources {
            if !v[at].sources.iter().any(|k| k.same_as(&s)) {
                v[at].sources.push(s);
            }
        }
    });
}

/// Opens again a Live Log Space no tab reads (closed, or not read yet since
/// the app started), from its sources alone: each Remote File is followed
/// again on its Device (connecting it) from its Starting Time, each Remote
/// Command runs again, and each Live Glob reads the files that match now
/// (watching for new ones unless it is stopped; a stopped one reads only
/// the files it had that are still there). A Device that cannot be reached
/// shows as any lost connection does, with Retry.
pub fn reopen(w: Ws, id: u64) {
    // A Dormant one that kept its lines shows them at once and reads on.
    wake_space(w, id);
    let Some((name, sources)) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| (e.name.clone(), e.sources.clone()))) else { return };
    let mut by_device: Vec<(String, Vec<(Follow, Option<String>)>)> = Vec::new();
    let mut globs = Vec::new();
    let mut browsers: Vec<SourceSpec> = Vec::new();
    let mut terminals: Vec<Option<String>> = Vec::new();
    for s in sources {
        let (device, what) = match s {
            SourceSpec::RemoteFile { device, path, starting_time } => (device, (Follow::File(path), starting_time)),
            SourceSpec::RemoteCommand { device, command } => (device, (Follow::Command(command), None)),
            SourceSpec::Logcat { device, buffers, packages, advanced } => (device, (Follow::Logcat(crate::device::LogcatSpec { buffers, packages, advanced }), None)),
            SourceSpec::LiveGlob { device, dir, pattern, stopped, files } => {
                globs.push((device, dir, pattern, stopped, files));
                continue;
            }
            // Browser Console sources: a tab or a URL Pattern of a Browser Device.
            b @ (SourceSpec::BrowserTab { .. } | SourceSpec::UrlPattern { .. }) => {
                browsers.push(b);
                continue;
            }
            // A Log Terminal: its shell does not start by itself (D11).
            SourceSpec::Terminal { folder, .. } => {
                terminals.push(folder);
                continue;
            }
            _ => continue,
        };
        match by_device.iter_mut().find(|(d, _)| *d == device) {
            Some((_, v)) => v.push(what),
            None => by_device.push((device, vec![what])),
        }
    }
    if by_device.is_empty() && globs.is_empty() && browsers.is_empty() && terminals.is_empty() {
        w.say(format!("Could not open {name}: it follows nothing"));
        return;
    }
    for folder in terminals {
        terminal::reopen(w, id, folder);
    }
    for (device, what) in by_device {
        follow_with(w, &device, what, Some(id), None, false);
    }
    for (device, dir, pattern, stopped, files) in globs {
        picker::reopen_glob(w, id, device, dir, pattern, stopped, files);
    }
    if !browsers.is_empty()
        && let Err(e) = browser::start_sources(w, id, &browsers)
    {
        log::warn!("Browser Console sources not started in Live Log Space {id}: {e}");
        w.say(e);
    }
}

/// The Live Log Space `id` stops reading (its last tab closed, or it was
/// removed): its sources close, the lines it held (its Remote Cache) go, its
/// Live Globs stop watching, and the connection to each of its Devices ends
/// unless something else still uses it. Opened again, it follows again
/// from its sources ([`reopen`]).
pub fn stop(w: Ws, id: u64) {
    crate::activity::record("live-stop", "a Live Log Space stopped reading".to_string());
    terminal::end(w, id);
    terminal::forget(id);
    end_shells(w, id);
    let mut left = let_go_lines(w, id);
    // A Dormant one held nothing: its Devices are those it follows on.
    left.extend(sources_devices(w, id));
    watch::forget(w, id);
    new_lines::seen(w, id);
    // The connection to a Device nothing reads any more ends.
    left.sort();
    left.dedup();
    for d in left {
        crate::devices::release(w, &d);
    }
}

/// The Live Log Space `id` becomes a Dormant Tab (past the Warm Tab Budget,
/// `crate::warm`): its sources close, the lines it held go (its Bookmarks
/// keep them as no longer held) and its Live Globs stop watching, but the
/// connection to its Device stays while a tab of the user's of it is open.
/// Its Agent Tabs alone do not keep it (live-tab-watch decision 6): their
/// next call connects again ([`uses_device`]). Chosen again, it follows
/// again from its sources ([`reopen`]).
pub fn let_go(w: Ws, id: u64) {
    crate::activity::record("live-dormant", "a Live Log Space went Dormant".to_string());
    // A Log Terminal's shell ends; its lines stay in its Remote Cache and its folder in the Log Space.
    terminal::end(w, id);
    end_shells(w, id);
    let mut left = match sleep_space(w, id) {
        Some(devices) => devices,
        None => let_go_lines(w, id),
    };
    left.extend(sources_devices(w, id));
    watch::forget(w, id);
    left.sort();
    left.dedup();
    for d in left {
        crate::devices::release(w, &d);
    }
}

/// The Live Log Space `id` goes Dormant keeping its lines in its Remote
/// Caches (decisions 4 and 7): its sources close, its Line Indexes and build
/// go, its Bookmarks are kept anchored to their lines, and its Live Globs
/// stop watching. None when it cannot (a file keeps its text in memory, see
/// [`LiveSpace::can_sleep`]): its lines go instead. The Devices it read from.
fn sleep_space(w: Ws, id: u64) -> Option<Vec<String>> {
    let ls = shared(id)?;
    {
        let mut g = lock(&ls);
        if g.dormant {
            return Some(Vec::new());
        }
        if !g.can_sleep() {
            return None;
        }
        // Anchored while its last build is there: its rows are theirs.
        let anchored = anchor_bookmarks(w, id, &g);
        SLEEPING_MARKS.with(|m| m.borrow_mut().insert(id, anchored));
        g.sleep();
    }
    // A Live Glob watch started before this ends.
    STOPS.with(|s| *s.borrow_mut().entry(id).or_insert(0) += 1);
    call::forget(id);
    let mut left: Vec<String> = lock(&ls).files.iter().map(|f| f.device.clone()).collect();
    if w.live.info.with_untracked(|m| m.contains_key(&id)) {
        w.live.info.update(|m| {
            if let Some(i) = m.remove(&id) {
                left.extend(i.files.into_iter().map(|f| f.device));
            }
        });
    }
    log::info!("Live Log Space {id} went Dormant: its lines stay in its Remote Caches");
    Some(left)
}

/// Whether the Live Log Space `id` is Dormant, its lines kept ([`sleep_space`]).
pub fn is_asleep(id: u64) -> bool {
    read_space(id, |ls| ls.dormant).unwrap_or(false)
}

/// The Live Log Space `id`, Dormant with its lines kept, is chosen again
/// (decision 4): each file is indexed again from its Remote Cache and its
/// rows show at once, and a new source reads on from its last Checkpoint
/// (only what was written since; a file rotated or cut meanwhile gives its
/// Break). A file with no Checkpoint is read again from its Starting Time.
/// Returns whether it woke.
fn wake_space(w: Ws, id: u64) -> bool {
    let Some(ls) = shared(id) else { return false };
    if !lock(&ls).dormant {
        return false;
    }
    let window = limits(w).window;
    let sources = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| e.sources.clone()).unwrap_or_default());
    lock(&ls).wake(|f, resume| {
        // A Log Terminal wakes without its shell: the first line typed starts it again.
        if f.what == Follow::Terminal {
            return Ok(terminal::wake_source(f));
        }
        let Some(d) = w.dev.get(&f.device) else { return Err(format!("No Device called {}", f.device)) };
        // Read from scratch: from its Starting Time, as it was followed.
        let start = sources.iter().find_map(|s| match s {
            SourceSpec::RemoteFile { starting_time, .. } if is_source_of(s, &f.device, &f.what) => starting_time.clone(),
            _ => None,
        });
        let start = if resume.is_some() { None } else { start };
        device::remote().follow_from(&d, &f.what, window, start.as_deref(), resume)
    });
    log::info!("Live Log Space {id} woke: its lines shown from its Remote Caches, reading on");
    start(w);
    tick_space(w, id, true);
    if let Some(sp) = w.loaded_space_untracked(id).filter(|_| !crate::state::is_quiet()) {
        w.activate(Some(sp));
    }
    true
}

/// The Terminal's own shells of the Log Space `id` end, and the folders the
/// prompt shows for them are forgotten (`term_shell`).
fn end_shells(w: Ws, id: u64) {
    crate::term_shell::close_space(id);
    w.term.cwd.update(|m| m.retain(|(space, _), _| *space != id));
}

/// What [`stop`] and [`let_go`] share: the sources close, the lines go.
/// The Devices it read from.
fn let_go_lines(w: Ws, id: u64) -> Vec<String> {
    // The tabs it read are found again by their latest URL: keep it before the sources close.
    browser::sync_space(w, id);
    STOPS.with(|s| *s.borrow_mut().entry(id).or_insert(0) += 1);
    call::forget(id);
    let mut left: Vec<String> = Vec::new();
    if let Some(shared) = SPACES.with(|s| s.borrow_mut().remove(&id)) {
        let mut ls = lock(&shared);
        ls.close();
        left.extend(ls.files.iter().map(|f| f.device.clone()));
        // The lines it held go: its Bookmarks keep them as no longer held
        // (a Dormant one's as they were anchored when it went Dormant).
        let anchored = SLEEPING_MARKS.with(|m| m.borrow_mut().remove(&id)).unwrap_or_else(|| anchor_bookmarks(w, id, &ls));
        if let Some(kept) = follow_bookmarks(w, id, &ls, anchored, false) {
            w.marks.kept.set(kept);
        }
        // Its Remote Caches close (a worker may still hold the space a moment)
        // and go with their folder.
        ls.files.clear();
    }
    remove_space_caches(id);
    if w.live.info.with_untracked(|m| m.contains_key(&id)) {
        w.live.info.update(|m| {
            if let Some(i) = m.remove(&id) {
                left.extend(i.files.into_iter().map(|f| f.device));
            }
        });
    }
    left
}

/// The Devices the Live Log Space `id` follows on, as kept.
fn sources_devices(w: Ws, id: u64) -> Vec<String> {
    w.spaces.with_untracked(|v| {
        v.iter()
            .find(|e| e.id == id && e.kind == SpaceKind::Live)
            .map(|e| {
                e.sources
                    .iter()
                    .filter_map(|s| match s {
                        SourceSpec::RemoteFile { device, .. }
                        | SourceSpec::RemoteCommand { device, .. }
                        | SourceSpec::LiveGlob { device, .. }
                        | SourceSpec::BrowserTab { device, .. }
                        | SourceSpec::UrlPattern { device, .. } => Some(device.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Whether a Live Log Space uses the Device `name`: one reading now (or
/// Warm: its sources Paused), or a tab of the user's of one that reads
/// nothing now (a Dormant Tab keeps the connection; closing its last tab
/// ends it). An Agent Tab alone does not keep it (live-tab-watch decision
/// 6): one on Watch or being called reads, and counts as such.
pub fn uses_device(w: Ws, name: &str) -> bool {
    if w.live.info.with_untracked(|m| m.values().any(|i| i.files.iter().any(|f| f.device == name))) {
        return true;
    }
    let tabbed: Vec<u64> = w.tabs.with_untracked(|v| v.iter().filter(|t| t.is_user()).map(|t| t.space).collect());
    tabbed.into_iter().any(|id| sources_devices(w, id).iter().any(|d| d == name))
}

/// Whether a Live Log Space reads a Browser Console of the Device `name` now:
/// its hub is theirs, and keeps trying while the browser is not there.
pub fn uses_browser(w: Ws, name: &str) -> bool {
    w.live.info.with_untracked(|m| m.values().any(|i| i.files.iter().any(|f| f.device == name && f.what.is_browser())))
}

/// The bytes of the lines the Live Log Space `id` holds in memory (0: not read now).
pub fn held_bytes(id: u64) -> u64 {
    read_space(id, |ls| ls.held_bytes()).unwrap_or(0)
}

/// `kubectl logs -f worker` -> `worker`: a Remote Command's name in its space.
pub fn command_name(c: &str) -> String {
    c.split_whitespace().filter(|t| !t.starts_with('-')).last().unwrap_or(c).to_string()
}

/// The Log Format a followed `what` reads with by itself: the one its name
/// (or `key`) picks, else None (Auto-detect). A Logcat with an Advanced line
/// layout reads with that layout's built-in Log Format instead, so its columns
/// are fixed from the first line, with no detection on a stream (a layout whose
/// lines are messages only, `raw`, has none); unless a Log Format was chosen
/// for Logcats, which then reads all of them.
pub(crate) fn own_format(lib: &[log_core::log_format::LogFormat], what: &Follow, name: &str) -> Option<log_core::log_format::LogFormat> {
    if let Follow::Logcat(spec) = what {
        let layout = spec.advanced.layout;
        if layout != log_core::adb::advanced::LogcatLayout::default() && crate::formats::chosen_for(std::path::Path::new(held::LOGCAT_KEY)).is_none() {
            return layout.format_id().and_then(|id| lib.iter().find(|f| f.id == id).cloned());
        }
    }
    crate::formats::format_for(lib, std::path::Path::new(name))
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

/// Every [`TICK`]: a Live Log Space no tab has stops (closing its last tab
/// stops it at once; this catches a space removed with its tabs); those
/// that read now ([`reads_now`]) are pumped and built, the others read
/// nothing (rule 44).
fn tick(w: Ws) {
    let ids: Vec<u64> = SPACES.with(|s| s.borrow().keys().copied().collect());
    let open: Vec<u64> = w.tabs.with_untracked(|v| v.iter().map(|t| t.space).collect());
    for id in ids {
        if !open.contains(&id) {
            stop(w, id);
        }
    }
    for id in settle_reads(w) {
        tick_space(w, id, false);
    }
    // The latest URL of each tab read is kept now and then, not at every change.
    if SYNC_TICKS.with(|c| {
        c.set(c.get().wrapping_add(1));
        c.get() % SYNC_EVERY == 0
    }) {
        browser::sync_last_urls(w);
    }
}

/// How many ticks pass between two times the latest URLs of the tabs read are kept (about a second).
const SYNC_EVERY: u32 = 8;

/// Which Live Log Spaces with a tab read now, made so at once: one no tab
/// reads has its sources Paused ([`hide`]), one read again has them
/// Resumed ([`wake`]). Returns those that read.
pub(crate) fn settle_reads(w: Ws) -> Vec<u64> {
    let ids: Vec<u64> = SPACES.with(|s| s.borrow().keys().copied().collect());
    let open: Vec<u64> = w.tabs.with_untracked(|v| v.iter().map(|t| t.space).collect());
    let mut reading = Vec::new();
    // A Dormant one reads nothing until it is chosen again (`reopen`).
    for id in ids.into_iter().filter(|id| open.contains(id) && !is_asleep(*id)) {
        if reads_now(w, id).is_some() {
            wake(w, id);
            // It reads again: its New Lines Sign goes.
            new_lines::seen(w, id);
            reading.push(id);
        } else {
            hide(w, id);
        }
    }
    reading
}

/// No tab reads the Live Log Space `id` now: its sources stop reading (they
/// are Paused, keeping where they stand and the connection), and its Live
/// Globs stop looking for new files. Once.
fn hide(w: Ws, id: u64) {
    let Some(ls) = shared(id) else { return };
    if !lock(&ls).set_hidden(true) {
        return;
    }
    log::info!("Live Log Space {id} stopped reading: no tab reads it (rule 44)");
    // What its files are now: from here, one that changes gives its tab the New Lines Sign.
    new_lines::left(w, id);
    crate::warm::check_soon(w);
}

/// A tab reads the Live Log Space `id` again: its sources read on from
/// where they stopped (what was written meanwhile comes with the next
/// pumps, nothing lost or twice), and its Live Globs look once at once.
fn wake(w: Ws, id: u64) {
    let Some(ls) = shared(id) else { return };
    if !lock(&ls).set_hidden(false) {
        return;
    }
    log::info!("Live Log Space {id} reads again: catching up");
    picker::rescan(w, id);
}

/// Whether the Live Log Space `id` reads nothing now (its tab was left).
pub fn is_hidden(id: u64) -> bool {
    read_space(id, |ls| ls.hidden).unwrap_or(false)
}

/// Reads what the sources of space `id` sent, builds the space again if it
/// changed (adding the new rows), and tells the UI. `first` (the space was
/// just made, or the user changed it): builds it now, on this thread, from
/// what it holds; else a worker pumps and builds it, and the UI thread takes
/// in the build when it is ready (a space a worker has now is passed over).
fn tick_space(w: Ws, id: u64, first: bool) {
    let Some(ls) = shared(id) else { return };
    if first {
        let (prepared, waits) = {
            let g = lock(&ls);
            (g.prepare(RULER_BUCKETS, CONTENTS_LABELS), g.needs_ui())
        };
        take_in(w, id, &ls, true, prepared, waits);
        return;
    }
    if !BUSY.with(|b| b.borrow_mut().insert(id)) {
        return;
    }
    // The File View shown, made on the worker too.
    let part = w.file.with_untracked(|f| f.as_ref().filter(|f| f.id == id).and_then(|f| f.part));
    w.root.run(|| {
        spawn(async move {
            // Not busy any more, whatever happens to the task.
            struct Done(u64);
            impl Drop for Done {
                fn drop(&mut self) {
                    let id = self.0;
                    let _ = BUSY.try_with(|b| b.borrow_mut().remove(&id));
                }
            }
            let _done = Done(id);
            let worker = ls.clone();
            let Ok((changed, prepared, waits)) = blocking(move || {
                // Locked only to pump and take what the build is made of: the
                // build itself is made with the lock let go, so Pause, Clear,
                // Close and the Terminal do not wait on it.
                let (changed, plan, waits) = {
                    let mut g = lock(&worker);
                    let changed = g.pump();
                    (changed, g.plan(), g.needs_ui())
                };
                let prepared = plan.map(|p| p.build(RULER_BUCKETS, CONTENTS_LABELS));
                if let (Some(p), Some(i)) = (&prepared, part) {
                    let _ = p.space.alone(i);
                }
                (changed, prepared, waits)
            })
            .await
            else {
                return;
            };
            // Stopped meanwhile (or stopped and followed again: another space).
            if !shared(id).is_some_and(|now| Arc::ptr_eq(&now, &ls)) {
                return;
            }
            take_in(w, id, &ls, changed, prepared, waits);
        })
    });
}

/// On the UI thread: takes in a build of space `id` (Bookmarks follow their
/// lines), shows it, and updates what the top bar and status bar show.
/// `waits`: a file waits on a lost connection or a sign-in (it shows on
/// every tick). An idle tick (nothing new, nothing built, nothing waiting)
/// does nothing. What a source says that its status does not (a Problem)
/// shows in the view, as a Break or in the lost strip, never in the toast:
/// an Undo there stays (reactive-overlay-close 04).
fn take_in(w: Ws, id: u64, ls: &Shared, changed: bool, prepared: Option<Prepared>, waits: bool) {
    // Gone Dormant while its build was made: nothing to show.
    if lock(ls).dormant {
        return;
    }
    let has_info = w.live.info.with_untracked(|m| m.contains_key(&id));
    if !changed && prepared.is_none() && !waits && has_info && w.live.signin.with_untracked(Option::is_none) {
        return;
    }
    let tried = prepared.is_some();
    if changed || tried {
        // An Agent Tab's call waits until nothing more comes (`call::caught_up`).
        call::fed(id);
    }
    // A file whose Remote Cache could not be written says so, once.
    for notice in lock(ls).take_notices() {
        w.say(notice);
    }
    let (built, kept) = match prepared {
        Some(p) => {
            let mut g = lock(ls);
            // Woken from Dormant: its Bookmarks as they were anchored then.
            let slept = SLEEPING_MARKS.with(|m| m.borrow_mut().remove(&id));
            let anchored = match &slept {
                Some(a) => a.clone(),
                None => anchor_bookmarks(w, id, &g),
            };
            let built = g.commit(p);
            let kept = if built.is_some() { follow_bookmarks(w, id, &g, anchored, true) } else { None };
            if built.is_none() && let Some(a) = slept {
                SLEEPING_MARKS.with(|m| m.borrow_mut().insert(id, a));
            }
            (built, kept)
        }
        None => (None, None),
    };
    // A build the space changed under is dropped: what it says of its files
    // waits for the next build (it would not match the rows shown).
    let stale = tried && built.is_none();
    sign_in(w, id);
    // Set out of the Live Log Space's lock: what it wakes may read it.
    if let Some(kept) = kept {
        w.marks.kept.set(kept);
    }
    let fresh = built.is_some();
    // One round of notifications for the batch: a region that reads the Log Space and its
    // Info (`shown`) runs once, not once per write.
    batch(|| {
        if let Some(space) = built {
            let shared = SharedSpace { id, space: space.clone(), part: None };
            w.put_loaded(id, SpaceKind::Live, space.clone());
            // The tab shown takes the new build without moving: the list keeps the
            // line in view where it is (its rows are keyed by line), and the
            // selection follows its lines (live-keep-place).
            let shown_before = w.file.with_untracked(|f| f.as_ref().filter(|f| f.id == id).map(|f| f.space.clone()));
            let showing = w.file.with_untracked(|f| f.as_ref().filter(|f| f.id == id).map(|f| f.part));
            let mut shown_now = None;
            match showing {
                Some(None) => {
                    w.stats.set(Some(space.stats.clone()));
                    shown_now = Some(space.clone());
                    w.file.set(Some(shared));
                }
                Some(Some(i)) => {
                    if let Some(alone) = space.alone(i) {
                        w.stats.set(Some(alone.stats.clone()));
                        shown_now = Some(alone.clone());
                        w.file.set(Some(SharedSpace { id, space: alone, part: Some(i) }));
                    }
                }
                None => {}
            }
            if let (Some(before), Some(now)) = (shown_before, shown_now) {
                keep_place(w, &before, &now);
            }
        }
        if !has_info || (!stale && (changed || waits || fresh)) {
            show_info(w, id);
        }
    });
}

/// The rows a new build of the Log Space shown moved (`before` was shown,
/// `now` is): the selection, the Line Selection and where a Shift-click
/// starts follow their lines by [`crate::space::Space::row_key`]. A selected
/// line no longer held goes to the oldest line held; a Line Selection loses
/// its lines that left, and is cleared when none is left. With Follow off, a line in view that left the Live Window takes
/// the view to the oldest line held, and only the rows that came below the
/// view count as new. (The list itself keeps the line in view where it is:
/// its rows are keyed by the same key, `grid`.) A build that only added rows
/// at the end (the same lineage) moves nothing.
fn keep_place(w: Ws, before: &crate::space::Space, now: &crate::space::Space) {
    let following = w.live.at_end.get_untracked();
    if before.lineage() == now.lineage() {
        let grew = now.len().saturating_sub(before.len());
        if !following && grew > 0 {
            w.live.unseen.set(w.live.unseen.get_untracked() + grew);
        }
        return;
    }
    let selected = w.selected.get_untracked();
    let lines = w.marks.lines.get_untracked();
    let anchor = w.marks.anchor.get_untracked();
    let text_row = w.marks.text_sel.with_untracked(|t| t.as_ref().map(|t| t.row));
    let view = w.live.view_rows.get_untracked().filter(|_| !following);
    // The rows asked about, by their line.
    let asked: Vec<usize> = selected.into_iter().chain(lines.iter().copied()).chain(anchor).chain(text_row).chain(view.into_iter().flat_map(|(a, b)| a..=b)).collect();
    if asked.is_empty() {
        return;
    }
    let keys: std::collections::HashMap<(u64, i64), usize> = asked.iter().filter_map(|&r| Some((before.row_key(r)?, usize::MAX))).collect();
    let rows = rows_now(now, keys);
    let to = |r: usize| before.row_key(r).and_then(|k| rows.get(&k).copied()).filter(|&n| n != usize::MAX);
    // The oldest line held, for a line that left.
    let oldest = (now.len() > 0).then_some(0);
    if let Some(r) = selected {
        let n = to(r).or(oldest);
        if n != selected {
            w.selected.set(n);
        }
    }
    if !lines.is_empty() {
        // Its lines that left go from it; none left, it is cleared.
        let mut moved: Vec<usize> = lines.iter().filter_map(|&r| to(r)).collect();
        moved.sort_unstable();
        moved.dedup();
        if moved != lines {
            w.marks.lines.set(moved);
        }
    }
    if let Some(r) = anchor {
        let n = to(r).or(oldest);
        if n != anchor {
            w.marks.anchor.set(n);
        }
    }
    if let Some(r) = text_row {
        match to(r) {
            Some(n) if n != r => w.marks.text_sel.update(|t| {
                if let Some(t) = t {
                    t.row = n;
                }
            }),
            Some(_) => {}
            None => w.marks.text_sel.set(None),
        }
    }
    if let Some((top, last)) = view {
        if (top..=last).any(|r| to(r).is_none() && before.row_key(r).is_some()) {
            // A line in view left the Live Window (its file's oldest go first, so
            // what was read is going): to the oldest line held, under the Break
            // that says older lines left.
            w.list.scroll_to_offset(px(0.0), false);
        }
        // New rows below the view only: those merged in above are not new to read.
        let below = |len: usize, at: usize| len.saturating_sub(at + 1);
        let grew = match to(last) {
            Some(n) => below(now.len(), n).saturating_sub(below(before.len(), last)),
            None => now.len().saturating_sub(before.len()),
        };
        if grew > 0 {
            w.live.unseen.set(w.live.unseen.get_untracked() + grew);
        }
    }
}

/// The row of `now` of each line in `keys` (`usize::MAX` for one it no
/// longer holds): one pass over its rows.
fn rows_now(now: &crate::space::Space, mut keys: std::collections::HashMap<(u64, i64), usize>) -> std::collections::HashMap<(u64, i64), usize> {
    let mut left = keys.len();
    for n in 0..now.len() {
        if left == 0 {
            break;
        }
        if let Some(k) = now.row_key(n) {
            if let Some(slot) = keys.get_mut(&k) {
                if *slot == usize::MAX {
                    *slot = n;
                    left -= 1;
                }
            }
        }
    }
    keys
}

/// What the top bar and status bar show of the Live Log Space `id`, against
/// the build shown now.
fn show_info(w: Ws, id: u64) {
    let space = w.loaded_space_untracked(id).map(|s| s.space);
    let Some(info) = read_space(id, |ls| info_of(ls, space.as_deref())) else { return };
    if w.live.info.with_untracked(|m| m.get(&id) != Some(&info)) {
        // A Terminal Log Space is named after the command it runs.
        terminal::sync_name(w, id, &info);
        if let Some(state) = info.files.iter().find(|f| f.what == Follow::Terminal).and_then(|f| f.terminal.as_ref()) {
            terminal::track_running(id, state);
            terminal::command_seen(w, id, state);
        }
        w.live.info.update(|m| {
            m.insert(id, info);
        });
    }
}

/// A file that cannot read until the user signs in to its Device (a password,
/// a host key to trust, a one-time code) connects the Device, which asks in a
/// dialog ([`ui::sign_in_overlay`]); when it is connected the files read again.
fn sign_in(w: Ws, id: u64) {
    let asks = sign_ins(id, |ls| ls.take_sign_ins()).unwrap_or_default();
    for device in asks {
        if w.dev.get(&device).is_none() || matches!(w.dev.rt_of(&device).conn, crate::devices::Conn::Connecting | crate::devices::Conn::On) {
            continue;
        }
        w.live.signin.set(Some(SignIn { device: device.clone(), owner: SignInOwner::Space(id) }));
        crate::devices::connect_quiet(w, &device);
    }
    // Connected meanwhile (here or by the Device's tab): the files that waited read again.
    let on: Vec<String> = read_space(id, |ls| ls.files.iter().filter(|f| f.asked).map(|f| f.device.clone()).collect()).unwrap_or_default();
    for device in on {
        if w.dev.rt_of(&device).conn == crate::devices::Conn::On {
            sign_ins(id, |ls| ls.signed_in(&device));
        }
    }
    if let Some(SignIn { device: n, .. }) = w.live.signin.get_untracked() {
        if w.dev.rt_of(&n).conn != crate::devices::Conn::Connecting {
            w.live.signin.set(None);
        }
    }
}

/// A Bookmark of a Live Log Space taken out of the rows of a build: its
/// File View (by the file's place now; None for the Log Space), each line
/// as (file now, place among every line that file held, number shown), and
/// its lines no longer held. `part` is `Err` when its file was removed.
#[derive(Clone)]
struct Anchored {
    id: u64,
    part: Result<Option<usize>, ()>,
    lines: Vec<(usize, i64, usize)>,
    gone: Vec<crate::marks::Gone>,
}

/// Before a build: the lines of the Bookmarks of Live Log Space `id`, by
/// what stays the same while rows move (the last build's rows are theirs).
fn anchor_bookmarks(w: Ws, id: u64, ls: &LiveSpace) -> Vec<Anchored> {
    w.marks.kept.with_untracked(|k| {
        k.bookmarks
            .iter()
            .filter(|b| b.space >> 16 == id)
            .map(|b| {
                let part = match (b.space & 0xffff) as usize {
                    0 => Ok(None),
                    p => ls.file_now(p - 1).map(Some).ok_or(()),
                };
                let old = match b.space & 0xffff {
                    0 => None,
                    p => Some(p as usize - 1),
                };
                let lines = b.rows.iter().filter_map(|&r| ls.line_at(r, old)).collect();
                let gone = b.gone.iter().filter_map(|g| Some(crate::marks::Gone { file: ls.same_file(g.file)?, ..g.clone() })).collect();
                Anchored { id: b.id, part, lines, gone }
            })
            .collect()
    })
}

/// After a build: each Bookmark's lines still held are its rows again; one
/// that left the Live Window stays as no longer held; one of a removed file
/// leaves it, and a Bookmark left with no line at all goes. Returns what
/// Undo keeps, when that changed.
fn follow_bookmarks(w: Ws, id: u64, ls: &LiveSpace, anchored: Vec<Anchored>, held: bool) -> Option<crate::marks::Kept> {
    if anchored.is_empty() {
        return None;
    }
    let mut kept = w.marks.kept.get_untracked();
    let before = kept.clone();
    for a in anchored {
        let Some(at) = kept.bookmarks.iter().position(|b| b.id == a.id) else { continue };
        let Ok(part) = a.part else {
            kept.bookmarks.remove(at);
            continue;
        };
        let mut rows = Vec::new();
        let mut gone = Vec::new();
        let name = |i: usize| ls.files.get(i).map(|f| f.name.clone()).unwrap_or_default();
        for (i, seq, line) in a.lines {
            match ls.row_held(i, seq, part).filter(|_| held) {
                Some(r) => rows.push(r),
                None => gone.push(crate::marks::Gone { file: i, seq, line, name: name(i) }),
            }
        }
        // A line no longer held stays so (a line read back by Load more, or
        // one of the same place after the Log Space opened again, is not it for sure).
        gone.extend(a.gone);
        rows.sort_unstable();
        rows.dedup();
        gone.sort_by_key(|g| (g.file, g.seq));
        gone.dedup_by_key(|g| (g.file, g.seq));
        let b = &mut kept.bookmarks[at];
        b.space = id << 16 | part.map_or(0, |p| p as u64 + 1);
        b.rows = rows.into();
        b.gone = gone.into();
        if b.is_empty() {
            kept.bookmarks.remove(at);
        }
    }
    for t in [&mut kept.target, &mut kept.last] {
        if t.is_some_and(|x| !kept.bookmarks.iter().any(|b| b.id == x)) {
            *t = None;
        }
    }
    (kept != before).then_some(kept)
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
            .enumerate()
            .map(|(i, f)| FileInfo {
                offset_ms: ls.offset_for_row(i),
                name: f.name.clone(),
                device: f.device.clone(),
                label: shown_source_here(&f.label()),
                what: f.what.clone(),
                live: f.status == log_core::live::SourceStatus::Live,
                status: f.status_label(),
                state: f.status.clone(),
                top: f.top(&ls.limits),
                lost: f.lost.as_ref().map(|l| (l.at.clone(), l.tries, l.next.saturating_duration_since(now).as_secs_f32().ceil() as u64)),
                why: f.lost.as_ref().and_then(|l| l.why.clone()),
                held: f.held(),
                errors: f.errors,
                arrival: f.arrival_time(),
                processes: f.processes.clone(),
                terminal: f.terminal.as_ref().map(|l| l.state()),
            })
            .collect(),
        offsets: sources::devices_in(ls).into_iter().map(|d| (d.clone(), ls.clock_offset(&d))).collect(),
        raw_time: ls.raw_time,
        order: Some(ls.order),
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

/// A Live control (Pause, Resume, Load more, Cancel load, Retry) on the
/// Live Log Space `id`: `f` changes where it stands, and the top bar and
/// status bar show it at once; no build is made here (the worker's next tick
/// builds what changed). `drop_build`: a build a worker made before is not
/// taken in. The space's id, if it is live.
fn control(w: Ws, id: u64, drop_build: bool, f: impl FnOnce(&mut LiveSpace)) -> Option<u64> {
    let ls = shared(id)?;
    {
        let mut g = lock(&ls);
        if drop_build {
            g.version += 1;
        }
        f(&mut g);
    }
    show_info(w, id);
    Some(id)
}

/// [`control`] on the Live Log Space shown.
fn control_shown(w: Ws, drop_build: bool, f: impl FnOnce(&mut LiveSpace)) -> Option<u64> {
    let (id, _, _) = shown(w)?;
    control(w, id, drop_build, f)
}

/// Pause: new lines wait, nothing is lost; the view, Filter and Bottom View
/// do not change (a build a worker is making now is not taken in).
pub fn pause(w: Ws) {
    crate::activity::record("live-pause", "paused".to_string());
    let name = w.space_name();
    if control_shown(w, true, |ls| ls.pause()).is_some() {
        w.say(format!("Paused {name} — new lines wait, nothing is lost"));
    }
}

/// Resume: a worker takes what waited at once.
pub fn resume(w: Ws) {
    crate::activity::record("live-pause", "resumed".to_string());
    let name = w.space_name();
    if let Some(id) = control_shown(w, false, |ls| ls.resume()) {
        tick_space(w, id, false);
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
        if let Some(name) = w.name_of(id) {
            w.shown_name.set(name);
        }
    }
    true
}

/// The Log Format of the Live Log Space `id` becomes `choice`: its files
/// are read again with it while it has several. `false` when it is not live.
pub fn set_format(w: Ws, id: u64, choice: log_core::log_format::FormatChoice) -> bool {
    let done = with_space(id, |ls| {
        ls.format = Some(choice);
        ls.apply_format();
    });
    if done.is_none() {
        return false;
    }
    tick_space(w, id, true);
    true
}

/// The Source File's Log Format of the file `key` (its `format_key()`, the
/// file's name) in the Live Log Space `id`: None when it has none, or the
/// space is not live.
#[allow(dead_code)] // for source-file-log-format 3.x/4.x/5.x (Shown Alone, the row menu, Undo)
pub fn source_format(id: u64, key: &str) -> Option<log_core::log_format::FormatChoice> {
    read_space(id, |ls| ls.source_formats.get(key).cloned()).flatten()
}

/// Every Source File's Log Format of the Live Log Space `id`, by file name
/// (None: it is not live).
#[allow(dead_code)] // for source-file-log-format 3.x/4.x/5.x (Shown Alone, the row menu, Undo)
pub fn source_formats(id: u64) -> Option<BTreeMap<String, log_core::log_format::FormatChoice>> {
    read_space(id, |ls| ls.source_formats.clone())
}

/// The file `key` of the Live Log Space `id` reads with `choice` when Shown
/// Alone from now on; kept with the Log Space (`spaces.json`) and across
/// reconnects. The space is built again; what the whole Log Space shows
/// does not change (`apply_format` does not use it). `false` when it is not live.
#[allow(dead_code)] // for source-file-log-format 3.x/4.x/5.x (Shown Alone, the row menu, Undo)
pub fn set_source_format(w: Ws, id: u64, key: &str, choice: log_core::log_format::FormatChoice) -> bool {
    adopt_upgraded_formats(w, id);
    let Some(map) = with_space(id, |ls| {
        ls.set_source_format(key, choice);
        ls.source_formats.clone()
    }) else {
        return false;
    };
    keep_source_formats(w, id, map);
    tick_space(w, id, true);
    true
}

/// Puts every Source File's Log Format of the Live Log Space `id` back to
/// `formats` (an Undo of a Log Format chosen with "every file", which wrote
/// them all). `false` when it is not live.
#[allow(dead_code)] // for source-file-log-format 3.x/4.x/5.x (Shown Alone, the row menu, Undo)
pub fn set_source_formats(w: Ws, id: u64, formats: BTreeMap<String, log_core::log_format::FormatChoice>) -> bool {
    adopt_upgraded_formats(w, id);
    let Some(map) = with_space(id, |ls| {
        ls.replace_source_formats(formats);
        ls.source_formats.clone()
    }) else {
        return false;
    };
    keep_source_formats(w, id, map);
    tick_space(w, id, true);
    true
}

/// A Live Log Space from an older version is given its Source File's Log
/// Formats when it is first read (`SpaceEntry::upgrade_file_formats`), which
/// can be after the space was made from its entry: the space takes them then.
fn adopt_upgraded_formats(w: Ws, id: u64) {
    let kept = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| e.live_file_formats.clone())).unwrap_or_default();
    if !kept.is_empty() {
        with_space(id, |ls| {
            if ls.source_formats.is_empty() {
                ls.replace_source_formats(kept);
            }
        });
    }
}

/// The Source File's Log Formats of the Live Log Space `id` go in its
/// entry, which is saved (`SpaceEntry::live_file_formats`).
fn keep_source_formats(w: Ws, id: u64, map: BTreeMap<String, log_core::log_format::FormatChoice>) {
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == id) {
            e.live_file_formats = map;
        }
    });
}

/// The Clock Offsets (milliseconds by Device; `os_words::LOCAL_DEVICE` for
/// this computer's files) and the "Giờ như trong file" switch of the Live
/// Log Space `id` (None: it is not live).
#[allow(dead_code)] // for multi-device-live-space 4.2 (Sources)
pub fn clock_state(id: u64) -> Option<(BTreeMap<String, i64>, bool)> {
    read_space(id, |ls| (ls.clock_offsets.clone(), ls.raw_time))
}

/// The Clock Offset of `device` in the Live Log Space `id` is now `ms`
/// (rounded to 100 ms, within ±1 hour; 0 takes it away): kept with the Log
/// Space (`spaces.json`) and the rows ordered again. Returns the offset
/// kept (None: the space is not live).
#[allow(dead_code)] // for multi-device-live-space 4.2 (Sources)
pub fn set_clock_offset(w: Ws, id: u64, device: &str, ms: i64) -> Option<i64> {
    let (now, all) = with_space(id, |ls| {
        ls.set_clock_offset(device, ms);
        (ls.clock_offset(device), ls.clock_offsets.clone())
    })?;
    keep_clock(w, id, Some(all), None);
    tick_space(w, id, true);
    Some(now)
}

/// "Giờ như trong file" of the Live Log Space `id` is now `raw`: its rows
/// show and sort by the time in the file, the offsets kept. `false` when it is not live.
#[allow(dead_code)] // for multi-device-live-space 4.2 (Sources)
pub fn set_raw_time(w: Ws, id: u64, raw: bool) -> bool {
    if with_space(id, |ls| ls.set_raw_time(raw)).is_none() {
        return false;
    }
    keep_clock(w, id, None, Some(raw));
    tick_space(w, id, true);
    true
}

/// The Row Order the Live Log Space `id` opens with: the one kept with it
/// (`SpaceEntry::row_order`), else Received. A new space may be given another
/// by the environment variable named in [`crate::row_order::ENV_LIVE_ORDER`]
/// (tests that read a merged timeline set Time with it).
pub(crate) fn kept_row_order(w: Ws, id: u64) -> RowOrder {
    let kept = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).and_then(|e| e.row_order));
    kept.filter(|o| o.allowed(true)).unwrap_or_else(crate::row_order::live_default)
}

/// The order the user listed the files of the Live Log Space `id` in
/// (`SpaceEntry::file_order`); empty: as they are held.
pub(crate) fn kept_file_order(w: Ws, id: u64) -> Vec<usize> {
    w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| e.file_order.clone()).unwrap_or_default())
}

/// The Live Log Space `id` is ordered by `order` from now on: its rows are
/// built again at once, from the order the lines came in or by time or file.
/// The line at the top of the view and the selected line stay (`keep_place`
/// maps the selection by the row key; the top row is found again here and
/// the list scrolled to it); with Follow on the view goes to the newest row
/// of the new order. `false` when it is no Live Log Space here, or it cannot
/// have `order`.
pub(crate) fn switch_row_order(w: Ws, id: u64, order: RowOrder) -> bool {
    // The line at the top of the Main View: by its key, which no order changes.
    let following = w.live.at_end.get_untracked();
    let main = w.file.with_untracked(|f| f.as_ref().is_some_and(|f| f.id == id && f.part.is_none()));
    let top = w
        .live
        .view_rows
        .get_untracked()
        .filter(|_| main && !following)
        .and_then(|(top, _)| w.file.with_untracked(|f| f.as_ref().and_then(|f| f.space.row_key(top))));
    let Some(changed) = with_space(id, |ls| ls.set_row_order(order)) else { return false };
    if !changed {
        return true;
    }
    tick_space(w, id, true);
    // A File View shows its file in the file's own order: nothing moved there.
    if !main {
        return true;
    }
    // Rows were not added: what the build says is new below the view is not.
    w.live.unseen.set(0);
    if following {
        w.list.scroll_to_end(false);
        return true;
    }
    if let Some(key) = top {
        let found = w.file.with_untracked(|f| f.as_ref().filter(|f| f.id == id && f.part.is_none()).map(|f| rows_now(&f.space, [(key, usize::MAX)].into())));
        if let Some(n) = found.and_then(|rows| rows.get(&key).copied()).filter(|&n| n != usize::MAX) {
            w.list.scroll_to_index(n as u32, percentage(0.0), px(0.0), false);
        }
    }
    true
}

/// Builds the Live Log Space `id` again now with what it holds (its files were put in another order).
pub(crate) fn rebuild_now(w: Ws, id: u64) {
    let listed = kept_file_order(w, id);
    if with_space(id, |ls| {
        ls.set_listed(listed);
        ls.force_rebuild()
    })
    .is_some()
    {
        tick_space(w, id, true);
    }
}

/// The Clock Offsets and the switch of the Live Log Space `id` go in its
/// entry, which is saved (`SpaceEntry::clock_offsets`, `raw_time`).
fn keep_clock(w: Ws, id: u64, offsets: Option<BTreeMap<String, i64>>, raw: Option<bool>) {
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == id) {
            if let Some(offsets) = offsets {
                e.clock_offsets = offsets;
            }
            if let Some(raw) = raw {
                e.raw_time = raw;
            }
        }
    });
}

/// The id of the Log Format the Live Log Space `id` reads with now (the
/// outer None: it is not live; the inner: Auto-detect).
pub fn reading_format_id(id: u64) -> Option<Option<String>> {
    read_space(id, |ls| ls.reading_format_id())
}

/// The Log Format of the files whose name (or command's) is `key` was
/// chosen: those followed in any Live Log Space take it as their own, and a
/// space that reads by it (one file) reads again. A file's own is kept by
/// that name, as the files of Live Log Spaces are looked up by it.
pub fn file_format_changed(w: Ws, key: &str) {
    let ids: Vec<u64> = SPACES.with(|s| s.borrow().keys().copied().collect());
    let lib = crate::formats::library();
    for id in ids {
        let hit = with_space(id, |ls| {
            let mut hit = false;
            for f in ls.files.iter_mut().filter(|f| f.format_key() == key) {
                // A Logcat with an Advanced layout has that layout's, unless one was chosen.
                let own = own_format(&lib, &f.what, key);
                f.set_own(own);
                hit = true;
            }
            if hit {
                ls.apply_format();
            }
            hit
        });
        if hit == Some(true) {
            tick_space(w, id, true);
        }
    }
}

/// Remove from Log Space on a file of a Live Log Space of several: it stops
/// being followed, and the space is built again without it. `false` when
/// the space is not live.
pub fn remove_file(w: Ws, id: u64, i: usize) -> bool {
    let name = w.name_of(id).unwrap_or_default();
    let what = w.live.info.with_untracked(|m| m.get(&id).and_then(|info| info.files.get(i).map(|f| (f.device.clone(), f.what.clone()))));
    let removed_on = what.as_ref().map(|(d, _)| d.clone());
    let Some((gone, formats)) = with_space(id, |ls| ls.remove(i).map(|g| (g, ls.source_formats.clone()))).flatten() else { return false };
    keep_source_formats(w, id, formats);
    w.file_removed(id, i);
    // It is not followed again when the Log Space opens again.
    if let Some((device, what)) = what {
        w.spaces.update(|v| {
            if let Some(e) = v.iter_mut().find(|e| e.id == id) {
                e.sources.retain(|s| !is_source_of(s, &device, &what));
                // Nor by a Live Glob that brought it.
                if let Follow::File(p) = &what {
                    for s in e.sources.iter_mut() {
                        if let SourceSpec::LiveGlob { device: d, files: Some(files), .. } = s
                            && *d == device
                        {
                            files.retain(|f| f != p);
                        }
                    }
                }
            }
        });
    }
    tick_space(w, id, true);
    // The file was shown alone, or the files after it moved up: the whole space shows.
    if w.file.with_untracked(|f| f.as_ref().is_some_and(|f| f.id == id && f.part.is_some())) {
        let sp = w.loaded_space_untracked(id);
        w.activate(sp);
    }
    // The file's own Device (a space may follow several).
    let removed_on = removed_on.unwrap_or_default();
    let device = shown_device_here(&removed_on);
    w.say(format!("Removed {gone} from {name} — it is no longer followed; the file on {device} is unchanged"));
    // The last file of a Device left: its connection ends unless something else uses it.
    crate::devices::release(w, &removed_on);
    true
}

pub fn clear(w: Ws) {
    let name = w.space_name();
    let mut freed = 0;
    // A Log Terminal's lines are not on any disk but its cache, which Clear empties: they are kept to put back.
    let mut kept = Vec::new();
    let id = shown(w).map(|(id, _, _)| id);
    if on_shown(w, |ls| {
        kept = ls.text_to_keep();
        freed = ls.clear();
    }) {
        w.selected.set(None);
        w.marks.lines.set(Vec::new());
        if let (Some(id), false) = (id, kept.is_empty()) {
            w.did(format!("Cleared {name} — {} lines freed; the shell and what runs in it go on", held::grouped(freed)), crate::state::Undo::Cleared { id, kept });
            return;
        }
        // Every Device the space follows files on (it may follow several).
        let device = shown(w).map(|(_, _, i)| device_states_of(&i).into_iter().map(|(d, _)| shown_device_here(&d)).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        w.say(format!("Cleared {name} — {} lines freed; the file{} on {device} unchanged", held::grouped(freed), if shown(w).is_some_and(|(_, _, i)| i.files.len() > 1) { "s are" } else { " is" }));
    }
}

/// ⌘Z after Clear on a Terminal Log Space: its lines and Breaks come back.
pub fn put_cleared_back(w: Ws, id: u64, kept: Vec<held::ClearedText>) {
    let mut put = 0;
    if with_space(id, |ls| put = ls.put_back(&kept)).is_some() && put > 0 {
        tick_space(w, id, true);
    }
}

/// Load more: `n` older lines (None: the Load More Step) of each Remote File.
pub fn load_more(w: Ws, n: Option<usize>) {
    let mut r = (0, 0);
    let name = w.space_name();
    if control_shown(w, false, |ls| r = ls.load_more(n)).is_none() {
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
    control_shown(w, false, |ls| ls.cancel_load());
}

pub fn back_to_window(w: Ws) {
    let window = limits(w).window;
    let devs = w.dev;
    let follow = move |f: &LiveFile| devs.get(&f.device).and_then(|d| {
        device::remote().follow(&d, &f.what, window).inspect_err(|e| log::warn!("follow live file failed: {} (Device {}): {e}", f.name, f.device)).ok()
    });
    if on_shown(w, |ls| ls.back_to_window(follow)) {
        w.say(format!("Back to the Live Window: the newest {} lines are kept", held::grouped(window)));
    }
}

/// Retry now on the Break: the Live Log Space shown reconnects at once.
pub fn retry(w: Ws) {
    if let Some((id, _, _)) = shown(w) {
        retry_space(w, id);
    }
}

/// Reconnect (the menu of a Live Log Space's row): every file of the Live
/// Log Space `id` waiting to reconnect tries at once, shown or not.
pub fn retry_space(w: Ws, id: u64) {
    control(w, id, false, |ls| ls.retry());
}

/// Download (a Remote File's Open in full): the whole file is read into a
/// copy on this computer, which opens as a new Static Log Space.
pub fn download(w: Ws, device: String, path: String) {
    let Some(d) = w.dev.get(&device) else { return };
    let base = path.rsplit('/').next().unwrap_or(&path).to_string();
    // Under a name no file of the downloads folder has: the file opened is the one just saved.
    let Some(local) = crate::devices::download_targets(&device, std::slice::from_ref(&path)).pop() else { return };
    w.say(format!("Reading all of {device}:{path} into a copy…"));
    w.root.run(|| {
        spawn(async move {
            let l2 = local.clone();
            let r = blocking(move || device::remote().download(&d, &path, &l2, &|_, _| {})).await.unwrap_or_else(|e| Err(e.to_string()));
            crate::devices::download_ended(&local);
            match r {
                Ok(()) => w.open_space(vec![local], None),
                Err(e) => w.say(format!("Could not read {base}: {e}")),
            }
        })
    });
}

/// Save output as .log…: what file `file` (a Remote Command) of the Live
/// Log Space `id` printed, held now, to a file.
/// Read and written off the UI thread (`marks::write_off_ui`).
pub fn save_output(w: Ws, id: u64, file: usize) {
    let Some((name, write)) = read_space(id, |ls| ls.files.get(file).map(|f| (f.name.clone(), f.write_later()))).flatten() else { return };
    let dir = downloads_dir();
    let to = dir.join(format!("{name}.log"));
    w.root.run(|| {
        spawn(async move {
            let path = to.clone();
            // Copied from its Remote Cache on disk, never read whole into memory.
            let r = crate::marks::write_off_ui(move || std::fs::create_dir_all(&dir).and_then(|_| write(&path))).await;
            match r {
                Ok(()) => w.say(format!("Saved the output of {name} to {}", crate::picker::tilde(&to))),
                Err(e) => {
                    log::warn!("save live output failed: {name} ({}): {}", to.display(), log_core::fail::describe(&e));
                    w.say(format!("Could not save {name}: {e}"));
                }
            }
        })
    });
}

/// Where downloads go: `$LOG_NSH_DOWNLOAD_DIR`, else `~/Downloads`.
fn downloads_dir() -> std::path::PathBuf {
    crate::picker::downloads_dir()
}

/// The view moved: Follow is on while its newest row shows; back there, the count of new rows goes.
pub fn viewed(w: Ws, rows: Option<(usize, usize)>) {
    if w.live.view_rows.get_untracked() != rows {
        w.live.view_rows.set(rows);
    }
    let last = rows.map(|(_, last)| last);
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
    android::install(w);
    picker::install_leave(w);
    install_sign_in_owner(w);
    watch::install(w);
    terminal_ui::install(w);
    new_lines::install(w);
    edit::install(w);
    crate::copy_one_file::install(w);
}

/// Whether the Live Log Space `id` reads now (it has its files and is not Dormant).
fn reading(id: u64) -> bool {
    read_space(id, |ls| !ls.dormant && !ls.files.is_empty()).unwrap_or(false)
}

/// The sign-in dialog belongs to the Live Log Space that asked for it: when
/// that space stops reading (its last tab closed, it was removed, or it went
/// Dormant) the dialog goes with it, its question answered Cancel. Another
/// space still waiting for the same Device takes the dialog over instead.
/// A Reload's dialog is its own to end.
pub fn install_sign_in_owner(w: Ws) {
    effect(move || {
        let Some(SignIn { device, owner: SignInOwner::Space(id) }) = w.live.signin.get() else { return };
        // Runs again when a Live Log Space starts or stops reading.
        w.live.info.with(|_| ());
        untracked(|| {
            if reading(id) {
                return;
            }
            let heir = spaces(w).into_iter().map(|(id, _)| id).find(|id| reading(*id) && read_space(*id, |ls| ls.files.iter().any(|f| f.asked && f.device == device)).unwrap_or(false));
            if let Some(next) = heir {
                w.live.signin.set(Some(SignIn { device, owner: SignInOwner::Space(next) }));
                return;
            }
            // The same as the dialog's Cancel.
            if w.dev.rt_of(&device).host_key.is_some() {
                crate::devices::trust(w, &device, false);
            } else {
                crate::devices::answer(w, &device, None);
            }
            w.live.signin.set(None);
        });
    });
}

/// What the Terminal takes before a command runs on the Live Log Space
/// `id`: each file's [`held::LiveFile::next_seq`].
pub fn mark(id: u64) -> Option<Vec<i64>> {
    read_space(id, |s| s.files.iter().map(|f| f.next_seq()).collect())
}

/// The lines of the Live Log Space `id` (or of its file `part`) that came
/// after `marks`: each one's file and place among every line it held.
pub fn lines_since(id: u64, part: Option<usize>, marks: &[i64]) -> Vec<(usize, i64)> {
    read_space(id, |s| s.lines_since(marks, part)).unwrap_or_default()
}

/// The rows of those of `lines` still held, sorted (none once they left the Live Window).
pub fn rows_held(id: u64, part: Option<usize>, lines: &[(usize, i64)]) -> Vec<usize> {
    read_space(id, |s| s.rows_held(lines, part)).unwrap_or_default()
}

/// The Live commands of the Command Palette (Pause/Resume, Clear, Load more,
/// Follow, Watch). Pause, Clear and Load more act on the Live Log Space of
/// the View of the run (shown or not: a Live Log Space is one for every tab
/// on it); Watch on the tab of that View (an agent's on its Agent Tab); Follow
/// moves the window's list, Follow other files… opens the picker: only
/// where they show.
pub fn register(w: Ws) {
    use crate::palette_ui::Command;
    use log_core::keymap::Command as K;
    w.palette.add(Command { keymap: Some(K::TogglePause), log_only: true, on: Some(is_paused), ..Command::view("live.pause", "Live", "Pause / Resume", pause_cmd) });
    w.palette.add(Command { log_only: true, ..Command::view("live.clear", "Live", "Clear", clear_cmd) });
    w.palette.add(Command { log_only: true, ..Command::view("live.load_more", "Live", "Load more", load_more_cmd) });
    w.palette.add(Command { keymap: Some(K::ToggleFollow), log_only: true, ..Command::window("live.follow", "Live", "Follow newest lines", follow_end) });
    w.palette.add(Command { log_only: true, asks: true, args: FOLLOW_OTHER_ARGS, ..Command::view("live.follow_other", "Live", "Follow other files…", follow_other_cmd) });
    w.palette.add(Command { log_only: true, on: Some(watch::shown_watched), args: WATCH_ARGS, ..Command::view("live.watch", "Live", "Watch", watch_cmd) });
}

/// What Watch takes (an agent turning it on or off on one of its tabs).
const WATCH_ARGS: &[crate::cmd_args::Arg] = &[crate::cmd_args::Arg::optional(
    "on",
    crate::cmd_args::ArgKind::Bool,
    "true puts the tab on Watch (it reads on while not shown; at most 3 tabs at once, the user's counted), false takes it off; without, it switches.",
)];

/// Watch: the tab of the View of `cx` (the tab shown, or an Agent Tab)
/// goes on Watch or off it, as from its menu (live-tab-watch decision 6):
/// `on` says which, else it switches. Refused on a tab of a Static Log
/// Space, of one with a Remote Command (it reads anyway), and past 3 tabs
/// on Watch, naming them.
fn watch_cmd(cx: &Ctx) -> Result<Value, String> {
    let w = cx.w;
    // The user's View only while it shows (an error otherwise).
    cx.tab_view()?;
    let i = if cx.view.is_user() { w.shown_tab() } else { w.tabs.with_untracked(|v| v.iter().position(|t| !t.is_user() && t.view == cx.view)) };
    let Some(i) = i else { return Err(crate::cmd_ctx::NO_LOG.into()) };
    let Some(t) = w.tabs.with_untracked(|v| v.get(i).copied()) else { return Err(crate::cmd_ctx::NO_LOG.into()) };
    let on = cx.flag("on").unwrap_or(!t.watch);
    match set_watch(w, i, on) {
        Ok(()) => {}
        Err(e) if e == WATCH_FULL => return Err(watch_full(w)),
        Err(e) => return Err(e),
    }
    let mut out = cx.note(watch::watch_said(&tab_name(w, &t), on));
    out["watch"] = Value::Bool(on);
    Ok(out)
}

/// What Follow other files… takes instead of the Open picker.
const FOLLOW_OTHER_ARGS: &[crate::cmd_args::Arg] = &[
    crate::cmd_args::Arg::required("paths", crate::cmd_args::ArgKind::Paths, "Files to follow too, on the Device the Live Log Space follows (on this computer for one of this computer's files)."),
    crate::cmd_args::Arg::optional("device", crate::cmd_args::ArgKind::Text, "The Device the files are on: needed when the Live Log Space follows files on several Devices; a saved Device's name, or this computer's."),
];

/// Follow other files…: `paths` join the Live Log Space of the View of
/// `cx` (shown or not), followed on its Device as the Open picker's Follow
/// does. Without, the Open picker on that Device (only on the View shown);
/// its Follow ends in the same [`follow`]. Run by an agent on a Device: Allow
/// devices and that Device's box (`mcp::gate`).
fn follow_other_cmd(cx: &Ctx) -> Result<Value, String> {
    let id = space_of(cx)?;
    let paths: Vec<String> = match cx.arg("paths").and_then(Value::as_array) {
        Some(a) => a.iter().filter_map(|p| p.as_str().map(|s| s.trim().to_string())).collect(),
        None => {
            follow_other_in(cx.window()?, id);
            return Ok(Value::Null);
        }
    };
    // A Log Space follows files on several Devices: the one the files are on is named.
    let device = match cx.text("device").map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => d.to_string(),
        None => match devices_of(cx.w, id).as_slice() {
            [one] => one.clone(),
            [] => return Err("this Live Log Space follows no file".into()),
            _ => return Err("this Live Log Space follows files on several Devices: say which one the files are on with device".into()),
        },
    };
    let local = device == LOCAL_DEVICE;
    if cx.actor.is_some() && !local {
        crate::mcp::gate(cx.w, crate::mcp::Level::Devices, Some(device.as_str()))?;
    }
    let mut what = Vec::new();
    for p in &paths {
        if local {
            let full = crate::picker::expand(p);
            if !full.is_file() {
                return Err(format!("no file at {p}"));
            }
            what.push(Follow::File(full.display().to_string()));
        } else {
            what.push(Follow::File(p.clone()));
        }
    }
    follow(cx.w, &device, what, Some(id), None);
    Ok(json!({ "space": id, "device": device, "following": paths }))
}

/// The Live Log Space of the View of `cx` (merged, or a file of it alone).
fn space_of(cx: &Ctx) -> Result<u64, String> {
    let v = cx.tab_view()?;
    let id = v.file.with_untracked(|f| f.as_ref().map(|f| f.id)).ok_or(crate::cmd_ctx::NO_LOG)?;
    if !cx.w.live.info.with_untracked(|m| m.contains_key(&id)) {
        return Err("not a Live Log Space".into());
    }
    Ok(id)
}

/// Pause / Resume: on screen as the user does it ([`toggle_pause`]); in
/// the background, the same on the View's Live Log Space, the list left
/// where it is.
fn pause_cmd(cx: &Ctx) -> Result<Value, String> {
    let id = space_of(cx)?;
    let w = cx.w;
    let paused = w.live.info.with_untracked(|m| m.get(&id).is_some_and(|i| i.paused.is_some()));
    if cx.on_screen() {
        toggle_pause(w);
        return Ok(json!({ "paused": !paused }));
    }
    let name = w.name_of(id).unwrap_or_default();
    if paused {
        crate::activity::record("live-pause", "resumed".to_string());
        control(w, id, false, |ls| ls.resume());
        tick_space(w, id, false);
    } else {
        crate::activity::record("live-pause", "paused".to_string());
        control(w, id, true, |ls| ls.pause());
    }
    let mut out = cx.shared_note(if paused { format!("Resumed {name}") } else { format!("Paused {name} — new lines wait, nothing is lost") });
    out["paused"] = Value::Bool(!paused);
    Ok(out)
}

/// Clear: on screen as the user does it ([`clear`]); in the background,
/// the View's Live Log Space, its selected line gone.
fn clear_cmd(cx: &Ctx) -> Result<Value, String> {
    let id = space_of(cx)?;
    if cx.on_screen() {
        clear(cx.w);
        return Ok(Value::Null);
    }
    let w = cx.w;
    let name = w.name_of(id).unwrap_or_default();
    let mut freed = 0;
    if with_space(id, |ls| freed = ls.clear()).is_none() {
        return Err("not a Live Log Space".into());
    }
    tick_space(w, id, true);
    cx.tab_view()?.selected.set(None);
    Ok(cx.shared_note(format!("Cleared {name} — {} lines freed; the files are unchanged", held::grouped(freed))))
}

/// Load more: on screen as the user does it ([`load_more`]); in the
/// background, the View's Live Log Space, the Load More Step.
fn load_more_cmd(cx: &Ctx) -> Result<Value, String> {
    let id = space_of(cx)?;
    let w = cx.w;
    if cx.on_screen() {
        load_more(w, None);
        return Ok(Value::Null);
    }
    let name = w.name_of(id).unwrap_or_default();
    let mut r = (0, 0);
    control(w, id, false, |ls| r = ls.load_more(None));
    Ok(cx.shared_note(match r {
        (0, 0) => format!("{name}: nothing older to read"),
        (0, _) => format!("{name} holds the Full Read Limit — Open in full reads the whole file"),
        _ => format!("Loading {} older lines of {name}", held::grouped(limits(w).step)),
    }))
}

/// Follow other files…: the Open picker on the Device of the Live Log Space
/// `id`, to type paths or globs; they join that space.
pub fn follow_other_in(w: Ws, id: u64) {
    let devices = devices_of(w, id);
    if devices.is_empty() {
        return;
    }
    w.open_picker();
    // One Device: the picker is on it. Several (or this computer's files
    // with a Device): the picker starts empty, for any Device to be typed.
    w.pk.q.set(match devices.as_slice() {
        [one] => format!("{one}:"),
        _ => String::new(),
    });
    w.live.pk.into.set(Some(id));
}
