//! The Open picker (⌘O) on a Device: `prod-2` lists its Default Logs'
//! folder with the Default Logs ticked; `prod-2:/var/log/api/` lists that
//! folder over SFTP (as the Device tab's Files does); a file or a glob ticks
//! what it names; `prod-2$ kubectl logs -f worker` is a Remote Command. The
//! verb is Follow: the files open in a new Live Log Space, or in one already
//! open ("Follow other files…" opens the picker on `prod-2:` into its space).

use crate::device::{self, Device, FileEntry, Follow};
use crate::devices::Conn;
use crate::kit::*;
use crate::picker::{Recent, Verb};
use crate::picker_ui::{Since, foot, go_button, opt, opt_off, options_button, orow, pop_menu, seg, sentence, tok};
use crate::state::*;
use nsh_core::element::input;
use nsh_core::prelude::*;
use std::rc::Rc;

/// The picker's Device part (on `Live`).
#[derive(Clone, Copy)]
pub struct PkState {
    /// The Live Log Space Follow adds to (None: a new one).
    pub into: Signal<Option<u64>>,
    pub into_menu: Signal<bool>,
    /// Files ticked, by path on the Device.
    pub ticks: Signal<Vec<String>>,
    /// The folder listed: Device, folder, and what it holds (`None`: being read).
    pub listing: Signal<Option<(String, String, Option<Result<Vec<FileEntry>, String>>)>>,
    /// The Device the Default Logs were ticked for.
    seeded: Signal<String>,
    /// The Device the picker started connecting (once: after a failure it
    /// waits for Try again).
    tried: Signal<String>,
}

impl PkState {
    pub fn new() -> Self {
        PkState { into: signal(None), into_menu: signal(false), ticks: signal(Vec::new()), listing: signal(None), seeded: signal(String::new()), tried: signal(String::new()) }
    }

    pub fn reset(self) {
        self.into.set(None);
        self.into_menu.set(false);
        self.ticks.set(Vec::new());
        self.seeded.set(String::new());
        self.tried.set(String::new());
    }
}

impl Default for PkState {
    fn default() -> Self {
        Self::new()
    }
}

/// What is typed, read for a Device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typed {
    /// A Device's name alone: its Default Logs.
    Device(String),
    /// `prod-2:` and what follows (a folder, a file, a glob; empty: the Device's home).
    Path(String, String),
    /// `prod-2$ kubectl logs -f worker`.
    Command(String, String),
}

pub fn parse(q: &str) -> Option<Typed> {
    let q = q.trim();
    if q.is_empty() {
        return None;
    }
    if let Some((d, c)) = q.split_once('$') {
        if !d.contains(':') && !d.contains('/') {
            return Some(Typed::Command(d.trim().to_string(), c.trim().to_string()));
        }
    }
    match q.split_once(':') {
        Some((d, p)) => Some(Typed::Path(d.trim().to_string(), p.trim().to_string())),
        None => Some(Typed::Device(q.to_string())),
    }
}

fn device_of(t: &Typed) -> &str {
    match t {
        Typed::Device(d) | Typed::Path(d, _) | Typed::Command(d, _) => d,
    }
}

/// The Device's Default Logs, as typed in its Settings (folders end with `/`).
fn default_logs(d: &Device) -> Vec<String> {
    d.default_logs.split([',', ' ']).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

/// The folder listed for what is typed.
fn dir_for(d: &Device, t: &Typed) -> String {
    match t {
        Typed::Path(_, p) if !p.is_empty() => device::dir_of(p),
        _ => device::dir_of(&d.home()),
    }
}

/// A rotated file (`app.log.1`) or an archive (`.gz`): not ticked by a Default Logs folder.
fn rotated_or_archive(name: &str) -> bool {
    name.rsplit('.').next().is_some_and(|ext| ext.chars().all(|c| c.is_ascii_digit()) || ext == "gz" || ext == "zip")
}

/// Lists the folder for what is typed, and ticks the Default Logs when only a Device is typed.
pub fn install(w: Ws) {
    let pk = w.live.pk;
    effect(move || {
        if !w.pk.open.get() {
            return;
        }
        let q = w.pk.q.get();
        if crate::picker::is_local(q.trim()) {
            return;
        }
        let Some(t) = parse(&q) else { return };
        let Some(d) = w.dev.get(device_of(&t)) else { return };
        // A Device with no Device Files (a Browser) lists nothing: its tabs are read from its own tab.
        if !d.kind.has_files() {
            return;
        }
        // Not connected yet: it connects first, and asks here (`connecting`).
        let conn = w.dev.rt.with(|m| m.get(&d.name).map(|r| r.conn)).unwrap_or_default();
        if d.supported() && conn != Conn::On {
            let name = d.name.clone();
            untracked(|| {
                if conn == Conn::Off && pk.tried.get() != name {
                    pk.tried.set(name.clone());
                    crate::devices::connect_quiet(w, &name);
                }
            });
            return;
        }
        if matches!(t, Typed::Command(..)) {
            return;
        }
        let dir = dir_for(&d, &t);
        untracked(|| {
            // Another Device: the ticks were its.
            if pk.listing.with(|l| l.as_ref().is_some_and(|(n, _, _)| *n != d.name)) {
                pk.ticks.set(Vec::new());
            }
            if pk.listing.with(|l| l.as_ref().is_some_and(|(n, p, r)| *n == d.name && *p == dir && r.is_some())) {
                return;
            }
            pk.listing.set(Some((d.name.clone(), dir.clone(), None)));
            let seed = matches!(t, Typed::Device(_)) && pk.seeded.get() != d.name;
            w.root.run(|| {
                spawn(async move {
                    let (d2, dir2) = (d.clone(), dir.clone());
                    let r = blocking(move || device::remote().list(&d2, &dir2)).await.unwrap_or_else(|e| Err(e.to_string()));
                    // Still only the Device typed: typing on (`prod-2:/var/log/c/c.log`)
                    // passes through `prod-2`, and its Default Logs must not win over
                    // the path typed meanwhile.
                    let still = w.pk.q.with_untracked(|q| matches!(parse(q), Some(Typed::Device(n)) if n == d.name));
                    if seed && still {
                        // The Default Logs: files as named, and the logs in a folder named.
                        let mut t = Vec::new();
                        for p in default_logs(&d) {
                            if p.ends_with('/') {
                                if p == dir {
                                    if let Ok(v) = &r {
                                        t.extend(v.iter().filter(|e| !e.is_dir && !rotated_or_archive(&e.name)).map(|e| format!("{dir}{}", e.name)));
                                    }
                                }
                            } else {
                                t.push(p);
                            }
                        }
                        pk.ticks.set(t);
                        pk.seeded.set(d.name.clone());
                    }
                    pk.listing.set(Some((d.name.clone(), dir, Some(r))));
                })
            });
        });
    });
}

/// The picker left a Device it was signing in to (another one is typed, a
/// path of this Mac, or it closed) while that one still asks: the question
/// is cancelled, so it is not left waiting where nobody sees it.
pub fn install_leave(w: Ws) {
    let pk = w.live.pk;
    effect(move || {
        let open = w.pk.open.get();
        let q = w.pk.q.get();
        let tried = pk.tried.get();
        if tried.is_empty() {
            return;
        }
        let here = open && !crate::picker::is_local(q.trim()) && parse(&q).is_some_and(|t| device_of(&t) == tried);
        if here {
            return;
        }
        untracked(|| {
            let rt = w.dev.rt_of(&tried);
            if rt.conn == Conn::Connecting && (rt.ask.is_some() || rt.host_key.is_some()) {
                crate::devices::release_quiet(w, &tried);
            }
            pk.tried.set(String::new());
        });
    });
}

/// The folder above the one listed on a Device, for Up (None at `/`, or
/// for a command).
pub fn up_of(w: Ws, q: &str) -> Option<String> {
    let t = parse(q)?;
    // With a pattern, a glob or a file typed: above the folder listed (ticket 20).
    if let Typed::Command(..) = &t {
        return None;
    }
    let name = device_of(&t).to_string();
    let dir = w.live.pk.listing.with(|l| l.as_ref().filter(|(n, _, _)| *n == name).map(|(_, d, _)| d.clone()))?;
    (dir != "/").then(|| format!("{name}:{}", device::dir_of(dir.trim_end_matches('/'))))
}

/// What Follow reads now: the files ticked, or the file or glob typed, or the command.
pub fn targets(w: Ws) -> Option<(String, Vec<Follow>, bool)> {
    let t = parse(&w.pk.q.get())?;
    let d = w.dev.get(device_of(&t))?;
    match &t {
        Typed::Command(_, c) if !c.is_empty() => return Some((d.name, vec![Follow::Command(c.clone())], false)),
        Typed::Command(..) => return Some((d.name, Vec::new(), false)),
        // An ADB Device has no files yet: its Logcat, with its own buffers and app.
        _ if d.kind == device::Kind::Adb => {
            let spec = d.logcat();
            // Its defaults with apps and a layout that has no pid on its lines read nothing (the note says why).
            let go = super::logcat_advanced_ui::blocked_by(&spec.advanced, "", &spec.packages).is_none();
            return Some((d.name.clone(), if go { vec![Follow::Logcat(spec)] } else { Vec::new() }, false));
        }
        _ => {}
    }
    let ticks = w.live.pk.ticks.get();
    if !ticks.is_empty() {
        return Some((d.name, ticks.into_iter().map(Follow::File).collect(), false));
    }
    let Typed::Path(_, p) = &t else { return Some((d.name, Vec::new(), false)) };
    if p.is_empty() || p.ends_with('/') {
        return Some((d.name, Vec::new(), false));
    }
    let entries = w.live.pk.listing.with(|l| match l {
        Some((n, dir, Some(Ok(v)))) if *n == d.name && *dir == device::dir_of(p) => Some(v.clone()),
        _ => None,
    });
    if device::is_glob(p) {
        // Files per Live Glob: the newest-changed files win.
        let cap = w.set.prefs.with_untracked(|p| p.number("globFiles")).max(1) as usize;
        let picks = entries.map(|v| device::glob_newest(p, &v, cap).0).unwrap_or_default();
        let dir = device::dir_of(p);
        return Some((d.name, picks.into_iter().map(|n| Follow::File(format!("{dir}{n}"))).collect(), true));
    }
    Some((d.name, vec![Follow::File(p.clone())], false))
}

/// The Rotated Files of `files` in the folder listed (`app.log.1`, `app.log.2.gz`).
fn rotated_of(w: Ws, files: &[String]) -> Vec<String> {
    let listing = w.live.pk.listing.with_untracked(|l| match l {
        Some((_, dir, Some(Ok(v)))) => Some((dir.clone(), v.clone())),
        _ => None,
    });
    let Some((dir, entries)) = listing else { return Vec::new() };
    let mut out = Vec::new();
    for f in files {
        if device::dir_of(f) != dir {
            continue;
        }
        let base = f.rsplit('/').next().unwrap_or(f);
        let all = entries.iter().filter(|e| !e.is_dir).map(|e| (e.name.clone(), e.size, e.modified));
        for r in log_core::remote::rotated::order_rotated(base, all) {
            let p = format!("{dir}{}", r.name);
            if !files.contains(&p) && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// Enter, Follow or Copy: the files open in a Live Log Space, or are copied
/// whole once into a new Static one.
pub fn go(w: Ws) {
    let Some((device, what, glob)) = targets(w) else { return };
    if what.is_empty() {
        return;
    }
    let o = w.pk.opt;
    let typed = match parse(&w.pk.q.get()) {
        Some(Typed::Path(_, p)) if glob => Some(p),
        _ => None,
    };
    let files: Vec<String> = what.iter().filter_map(|f| if let Follow::File(p) = f { Some(p.clone()) } else { None }).collect();
    if o.copy.get_untracked() && files.len() == what.len() {
        let mut all = files.clone();
        if o.rot.get_untracked() {
            all.extend(rotated_of(w, &files));
        }
        w.close_picker();
        crate::devices::open_files(w, &device, all, false);
        w.say(format!("Copying {} of {device} into a new Static Log Space…", names_of(&what).join(", ")));
        crate::picker_ui::keep_recent(w, Recent { name: device.clone(), paths: files.into_iter().map(Into::into).collect(), device: Some(device), verb: Verb::Copy, glob: typed, at: crate::picker::now() });
        return;
    }
    let into = w.live.pk.into.get();
    let name = o.live_name.get_untracked().map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    let start = o.since.get_untracked().start(&o.at.get_untracked());
    w.close_picker();
    if !files.is_empty() {
        crate::picker_ui::keep_recent(w, Recent { name: name.clone().unwrap_or_else(|| device.clone()), paths: files.into_iter().map(Into::into).collect(), device: Some(device.clone()), verb: Verb::Follow, glob: typed.clone(), at: crate::picker::now() });
    }
    match typed {
        Some(pat) => follow_glob(w, &device, what, into, name, start, pat),
        None => super::follow_since(w, &device, what, into, name, start),
    }
}

/// Follows `what`, the files of the glob `pat` on `device` now, in the Live
/// Log Space `into` or a new one called `name`, each from `start`. The
/// files a Live Glob brings are not kept as sources of their own: the glob
/// is, with the files it brought, and finds what matches when the Log Space
/// opens again (a stopped one: only the files it had); it keeps looking for
/// files that start to match.
pub(crate) fn follow_glob(w: Ws, device: &str, what: Vec<Follow>, into: Option<u64>, name: Option<String>, start: Option<String>, pat: String) {
    let start = start.filter(|t| !t.trim().is_empty());
    let what = what.into_iter().map(|f| (f, start.clone())).collect();
    let Some(id) = super::follow_with(w, device, what, into, name, false) else { return };
    let dir = device::dir_of(&pat);
    let pattern = pat.strip_prefix(&dir).unwrap_or(&pat).to_string();
    let space_name = w.name_of(id).unwrap_or_default();
    super::keep_sources(w, id, &space_name, vec![crate::saved::SourceSpec::LiveGlob { device: device.to_string(), dir, pattern, stopped: false, files: None }]);
    super::edit::keep_glob_files(w, id, device, &pat);
    watch_glob(w, id, device.to_string(), pat);
}

/// A Live Glob of the Live Log Space `id` opened again: the files of
/// `dir``pattern` on `device` now (up to Files per Live Glob, the newest
/// first) are followed; unless the glob is stopped, it watches for new ones.
/// Stopped, it follows only the files it `had` that are still there
/// ([`super::edit::reopen_picks`]).
pub fn reopen_glob(w: Ws, id: u64, device: String, dir: String, pattern: String, stopped: bool, had: Option<Vec<String>>) {
    let Some(d) = w.dev.get(&device) else {
        w.say(format!("No Device called {device}"));
        return;
    };
    let pat = format!("{dir}{pattern}");
    // Opened again without showing (an Agent Tab, a tab on Watch at start):
    // its files do not show it when they come either.
    let quiet = crate::state::is_quiet();
    w.root.run(|| {
        spawn(async move {
            let (d2, dir2) = (d.clone(), dir.clone());
            match blocking(move || device::remote().list(&d2, &dir2)).await {
                Ok(Ok(v)) => {
                    let cap = w.set.prefs.with_untracked(|p| p.number("globFiles")).max(1) as usize;
                    let (picks, waiting) = super::edit::reopen_picks(&pat, &v, cap, stopped, had.as_deref());
                    // Files per Live Glob counts the files of this Device: another Device's files are not this glob's.
                    let followed = super::followed_files_on(w, id, &device);
                    let new: Vec<(Follow, Option<String>)> = picks.into_iter().map(|n| format!("{dir}{n}")).filter(|p| !followed.contains(p)).map(|p| (Follow::File(p), None)).collect();
                    let room = cap.saturating_sub(followed.len());
                    let more = new.len().saturating_sub(room) + waiting;
                    let new: Vec<_> = new.into_iter().take(room).collect();
                    if new.is_empty() && !super::is_live(w, id) {
                        w.say(format!("No file of {pat} on {device} now"));
                    }
                    if quiet {
                        crate::state::quietly(|| super::follow_with(w, &device, new, Some(id), None, false));
                    } else {
                        super::follow_with(w, &device, new, Some(id), None, false);
                    }
                    super::edit::keep_glob_files(w, id, &device, &pat);
                    if more > 0 {
                        w.say(format!("{} of {pat} wait — Files per Live Glob is {cap}", plural(more, "more file")));
                    }
                    if !stopped && super::is_live(w, id) {
                        watch_glob(w, id, device, pat);
                    }
                }
                Ok(Err(e)) => w.say(format!("Could not look for {pat} on {device}: {e}")),
                Err(e) => w.say(format!("Could not look for {pat} on {device}: {e}")),
            }
        })
    });
}

/// One click on a Device's Recent entry: Follow or Copy again what it did.
pub fn reopen(w: Ws, r: Recent) {
    let Some(device) = r.device.clone() else { return };
    if w.dev.get(&device).is_none() {
        w.say(format!("No Device called {device} any more"));
        return;
    }
    let files: Vec<String> = r.paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    crate::picker_ui::keep_recent(w, Recent { at: crate::picker::now(), ..r.clone() });
    if r.verb == Verb::Copy {
        crate::devices::open_files(w, &device, files, false);
        return;
    }
    let what = files.into_iter().map(Follow::File).collect();
    let name = Some(r.name.clone()).filter(|n| *n != device);
    match r.glob {
        Some(pat) => follow_glob(w, &device, what, None, name, None, pat),
        None => super::follow(w, &device, what, None, name),
    }
}

fn names_of(what: &[Follow]) -> Vec<String> {
    what.iter()
        .map(|f| match f {
            Follow::File(p) => p.rsplit('/').next().unwrap_or(p).to_string(),
            Follow::Command(c) => c.clone(),
            Follow::Tab(url) => crate::device::browser_url::host_path(url),
            Follow::UrlPattern(p) => crate::device::browser_url::pattern_text(p),
            Follow::Logcat(spec) => spec.name("").trim_start_matches(':').to_string(),
            Follow::Terminal => "Terminal".to_string(),
        })
        .collect()
}

thread_local! {
    /// Each Live Glob's watch, by Live Log Space and `device:pattern`: a
    /// watch started before the count changed ends (the glob was stopped,
    /// edited, or watched anew).
    static WATCHES: std::cell::RefCell<std::collections::HashMap<(u64, String), u64>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The watch of the glob `pat` on `device` in the Live Log Space `id` now.
fn watch_turn(id: u64, device: &str, pat: &str) -> u64 {
    WATCHES.with(|m| m.borrow().get(&(id, format!("{device}:{pat}"))).copied().unwrap_or(0))
}

/// Ends the watch of the glob `pat` on `device` in the Live Log Space `id`
/// (Stop watching, or Edit… gave it other values); the turn of the next one.
pub(crate) fn end_watch(id: u64, device: &str, pat: &str) -> u64 {
    WATCHES.with(|m| {
        let mut m = m.borrow_mut();
        let n = m.entry((id, format!("{device}:{pat}"))).or_insert(0);
        *n += 1;
        *n
    })
}

/// Every "Look for new files every" seconds, while the Live Log Space `id`
/// is open: files of the glob `pat` that are not followed yet join it, up to
/// Files per Live Glob; the status bar says how many more wait. While no tab
/// reads it (rule 44) it looks for nothing; read again, it looks at once
/// ([`rescan`]). A watch of the same glob started before ends.
pub fn watch_glob(w: Ws, id: u64, device: String, pat: String) {
    let secs = w.set.prefs.with_untracked(|p| p.number("globScan")).max(1);
    let turn = end_watch(id, &device, &pat);
    look_after(w, id, device, pat, turn, std::time::Duration::from_secs(secs));
}

/// Resume watching: looks for new files of the glob at once (those that
/// appeared while it was stopped join), then as [`watch_glob`] does.
pub fn watch_glob_now(w: Ws, id: u64, device: String, pat: String) {
    let turn = end_watch(id, &device, &pat);
    look_after(w, id, device, pat, turn, std::time::Duration::ZERO);
}

/// One look at the folder of the glob `pat` after `delay`, then the next,
/// while this watch (`turn`) is the glob's and the Live Log Space reads
/// (a stop since, its tab closed, ends it even if it reads again).
fn look_after(w: Ws, id: u64, device: String, pat: String, turn: u64, delay: std::time::Duration) {
    let secs = w.set.prefs.with_untracked(|p| p.number("globScan")).max(1);
    let stops = super::stops(id);
    let still = move |device: &str, pat: &str| super::stops(id) == stops && watch_turn(id, device, pat) == turn;
    w.root.run(|| {
        set_timeout(delay, move || {
            if !super::is_live(w, id) || !still(device.as_str(), pat.as_str()) {
                return;
            }
            if super::is_hidden(id) {
                look_after(w, id, device, pat, turn, std::time::Duration::from_secs(secs));
                return;
            }
            scan_glob(w, id, device, pat, Some((stops, turn)));
        })
    });
}

/// Looks once for files of the glob `pat` on `device` that are not followed
/// yet by the Live Log Space `id`: they join it (without showing it when
/// another tab shows). `again`: the watch's count of stops and its turn, to
/// look again later ([`look_after`]) unless it stopped or was edited since.
fn scan_glob(w: Ws, id: u64, device: String, pat: String, again: Option<(u64, u64)>) {
    let Some(d) = w.dev.get(&device) else { return };
    let dir = device::dir_of(&pat);
    let stops = super::stops(id);
    w.root.run(|| {
        spawn(async move {
            let (d2, dir2) = (d.clone(), dir.clone());
            if let Ok(Ok(v)) = blocking(move || device::remote().list(&d2, &dir2)).await {
                let cap = w.set.prefs.with_untracked(|p| p.number("globFiles")).max(1) as usize;
                let (picks, waiting) = device::glob_newest(&pat, &v, cap);
                // Files per Live Glob counts the files of this Device: another Device's files are not this glob's.
                let followed = super::followed_files_on(w, id, &device);
                let new: Vec<Follow> = picks.into_iter().map(|n| format!("{dir}{n}")).filter(|p| !followed.contains(p)).map(Follow::File).collect();
                let room = cap.saturating_sub(followed.len());
                let more = new.len().saturating_sub(room) + waiting;
                let new: Vec<Follow> = new.into_iter().take(room).collect();
                let current = again.is_none_or(|(_, t)| watch_turn(id, &device, &pat) == t);
                if super::is_live(w, id) && super::stops(id) == stops && current {
                    if !new.is_empty() {
                        let n = new.len();
                        let what: Vec<(Follow, Option<String>)> = new.into_iter().map(|f| (f, None)).collect();
                        if super::reads_now(w, id) == Some(super::Reason::Shown) {
                            super::follow_with(w, &d.name, what, Some(id), None, false);
                        } else {
                            crate::state::quietly(|| super::follow_with(w, &d.name, what, Some(id), None, false));
                        }
                        super::edit::keep_glob_files(w, id, &d.name, &pat);
                        w.say(format!("{} of {pat} joined", plural(n, "new file")));
                    } else if more > 0 {
                        w.say(format!("{} of {pat} wait — Files per Live Glob is {cap}", plural(more, "more file")));
                    }
                }
            }
            if let Some((s, t)) = again
                && super::stops(id) == s
                && watch_turn(id, &device, &pat) == t
            {
                let secs = w.set.prefs.with_untracked(|p| p.number("globScan")).max(1);
                look_after(w, id, device, pat, t, std::time::Duration::from_secs(secs));
            }
        })
    });
}

/// The Live Log Space `id` reads again after its tab was left: each of its
/// Live Globs that is not stopped looks for new files once, now.
pub(crate) fn rescan(w: Ws, id: u64) {
    let globs: Vec<(String, String)> = w.spaces.with_untracked(|v| {
        v.iter()
            .find(|e| e.id == id)
            .map(|e| {
                e.sources
                    .iter()
                    .filter_map(|s| match s {
                        crate::saved::SourceSpec::LiveGlob { device, dir, pattern, stopped: false, .. } => Some((device.clone(), format!("{dir}{pattern}"))),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    });
    for (device, pat) in globs {
        scan_glob(w, id, device, pat, None);
    }
}

fn note(t: impl Into<SharedString>, color: u32) -> View {
    view().p(px(sp::XL2)).child(text(t.into()).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(color)))
}

/// A Device not connected yet, in place of its folder: the steps of
/// connecting, then what it asks (a password, a key's passphrase, a one-time
/// code, a host key to trust), answered here; or why it failed, with Try
/// again. None once it is connected.
fn connecting(w: Ws, name: &str) -> Option<View> {
    let d = w.dev.get(name)?;
    let n = name.to_string();
    // The card is part of the list's `dynamic`: it reads the Device's state through a memo of
    // just what it decides on, so a write to another part of `w.dev.rt` (a transfer chunk, a
    // cwd tick, another Device) does not make the whole card again under the sign-in field.
    let state = computed({
        let (devs, n) = (w.dev, n.clone());
        move || devs.rt.with(|m| m.get(&n).map(|r| (r.conn, r.error.clone(), r.lost_at.clone()))).unwrap_or_default()
    });
    let (conn, error, lost_at) = state.get();
    if !d.supported() || !d.kind.has_files() || conn == Conn::On {
        return None;
    }
    let title = view()
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .child(icon(ic::DEVICES, size::ICON).text_color(rgb(pal::HINT.get())))
        .child(ui(format!("Connecting to {name}")).text_size(px(font::LG)).font_weight(weight::semibold()).text_color(rgb(pal::FG.get())))
        .child(mono(d.full()).flex_1().truncate().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
    let mut card = view().mx(px(sp::XL2)).my(px(sp::LG)).p(px(sp::XXL)).gap(px(sp::XL)).rounded(px(radius::XL)).border_1().border_color(rgb(pal::LINE.get())).bg(rgb(pal::BG.get())).test_id("pk-connecting").child(title);
    let failed = conn == Conn::Off && w.live.pk.tried.get() == n && !error.is_empty();
    if failed || (conn == Conn::Lost && d.asks) {
        let why = if failed { format!("Could not connect: {error}") } else { format!("Connection lost at {lost_at}.") };
        let again = n.clone();
        let settings = n.clone();
        return Some(
            card.child(text(why).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())).test_id("pk-connect-error")).child(
                view()
                    .flex_row()
                    .gap(px(sp::MD))
                    .child(crate::devices::tab::button("Try again", "pk-connect-again", true, move || crate::devices::connect_quiet(w, &again)))
                    .child(crate::devices::tab::button("Device Settings", "pk-connect-settings", false, move || {
                        w.close_picker();
                        crate::devices::open_settings(w, &settings);
                    })),
            ),
        );
    }
    card = card.child(crate::devices::tab::sign_in(w, n.clone()));
    let cancel = crate::devices::tab::button("Cancel", "pk-connect-cancel", false, move || {
        if w.dev.rt_of(&n).host_key.is_some() {
            crate::devices::trust(w, &n, false);
        } else if w.dev.rt_of(&n).ask.is_some() {
            crate::devices::answer(w, &n, None);
        } else {
            crate::devices::release_quiet(w, &n);
            crate::picker_ui::go_back(w);
        }
    });
    Some(view().py(px(sp::XS)).child(card.child(view().flex_row().child(spacer()).child(cancel))))
}

/// The list of the picker when a Device is typed.
pub fn body(w: Ws) -> View {
    let pk = w.live.pk;
    let q = w.pk.q.get();
    let Some(t) = parse(&q) else { return view() };
    let name = device_of(&t).to_string();
    let Some(_) = w.dev.get(&name) else {
        // Not a saved Device: the ones whose names start so.
        let all = w.dev.list.get();
        let like: Vec<Device> = all.into_iter().filter(|d| d.name.starts_with(&name)).collect();
        if like.is_empty() || name.contains('@') {
            return note(format!("No Device called {name}. Add it in the Devices dock (Add Device… or Quick Connect), then type its name here."), pal::MUTED.get());
        }
        let mut v = view().py(px(sp::XS)).child(crate::picker_ui::head("Devices".into()));
        for d in like {
            let n = d.name.clone();
            v = v.child(
                row_btn()
                    .h(px(size::FIELD_H))
                    .gap(px(sp::MD))
                    .px(px(sp::XL2))
                    .test_id(&format!("pk-device-{n}"))
                    .on_press(move || crate::picker_ui::nav(w, n.clone()))
                    .child(icon(ic::DEVICES, size::ICON).text_color(rgb(pal::HINT.get())))
                    .child(mono(d.name.clone()).text_size(px(font::MD)).text_color(rgb(pal::FG.get())))
                    .child(mono(d.full()).flex_1().truncate().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))),
            );
        }
        return v;
    };
    // An ADB Device: its Logcat (Device Files come later), or a command.
    if let Some(d) = w.dev.get(&name).filter(|d| d.kind == device::Kind::Adb && !matches!(t, Typed::Command(..))) {
        let spec = d.logcat();
        return view()
            .py(px(sp::XS))
            .child(crate::picker_ui::head(format!("{name} · ADB")))
            .child(
                view()
                    .h(px(size::FIELD_H))
                    .flex_row()
                    .items_center()
                    .gap(px(sp::MD))
                    .px(px(sp::XL2))
                    .bg(rgb(pal::SELECTED.get()))
                    .test_id("pk-logcat")
                    .child(checkbox(true, size::ICON, pal::ACCENT.get(), ic::CHECK))
                    .child(mono(spec.name(&name)).flex_1().min_w(px(0.0)).truncate().text_size(px(font::MD)).text_color(rgb(pal::FG.get())))
                    .child(mono(spec.buffers_arg()).flex_none().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))),
            )
            .child(match super::logcat_advanced_ui::blocked_by(&spec.advanced, "", &spec.packages) {
                Some(why) => note(format!("Not followed: {why}. Change its Logcat defaults in its Settings."), pal::ERROR.get()),
                None if spec.advanced.is_default() => note(format!("Follow reads its Logcat; the app and buffers are its defaults (its Settings), or chosen in its tab. {name}$ <command> follows a command."), pal::MUTED.get()),
                None => note(format!("Follow reads its Logcat with its defaults (its Settings), Advanced: {}. {name}$ <command> follows a command.", spec.advanced.summary().replace('\n', ", ")), pal::MUTED.get()),
            });
    }
    if let Some(v) = connecting(w, &name) {
        return v;
    }
    if let Typed::Command(_, c) = &t {
        return note(
            if c.is_empty() { format!("Type the command to run on {name}; its output is the log: {name}$ kubectl logs -f worker") } else { format!("Runs {c} on {name}; what it prints is the log, read as it comes.") },
            pal::MUTED.get(),
        );
    }
    let glob = matches!(&t, Typed::Path(_, p) if device::is_glob(p));
    let listing = pk.listing.get();
    let Some((n, dir, r)) = listing.filter(|(n, _, _)| *n == name) else { return note(format!("Reading {name}…"), pal::FAINT.get()) };
    let _ = n;
    let mut v = view().py(px(sp::XS));
    // The folder listed, always, with the `..` row: typing a pattern moves no row (ticket 20).
    v = v.child(crate::picker_ui::head(format!("{name}:{dir}")));
    if let Some(up) = crate::picker_ui::up_row(w) {
        v = v.child(up);
    }
    let entries = match r {
        None => return v.child(note(format!("Listing {dir} on {name}…"), pal::FAINT.get())),
        Some(Err(e)) => return v.child(note(format!("Can't list {dir} on {name}: {e}"), pal::ERROR.get())),
        Some(Ok(e)) => e,
    };
    let typed_path = match &t {
        Typed::Path(_, p) => p.clone(),
        _ => String::new(),
    };
    let picks = if glob { device::glob_picks(&typed_path, &entries) } else { Vec::new() };
    let ticks = pk.ticks.get();
    let copy = w.pk.opt.copy.get();
    for e in entries {
        let full = format!("{dir}{}", e.name);
        if e.is_dir {
            let (n2, into) = (name.clone(), format!("{full}/"));
            v = v.child(
                row_btn()
                    .h(px(size::FIELD_H))
                    .gap(px(sp::MD))
                    .px(px(sp::XL2))
                    .test_id(&format!("pk-dir-{}", e.name))
                    .on_press(move || crate::picker_ui::nav(w, format!("{n2}:{into}")))
                    .child(icon(ic::FOLDER, size::ICON).text_color(rgb(pal::HINT.get())))
                    .child(mono(format!("{}/", e.name)).text_size(px(font::MD)).text_color(rgb(pal::FG.get()))),
            );
            continue;
        }
        // An archive cannot grow: it is copied whole (Copy whole), not followed.
        let archive = (e.name.ends_with(".gz") || e.name.ends_with(".zip")) && !copy;
        let on = !archive && (ticks.contains(&full) || picks.contains(&e.name) || (!glob && typed_path == full));
        let f2 = full.clone();
        let row = view()
            .h(px(size::FIELD_H))
            .flex_row()
            .items_center()
            .gap(px(sp::MD))
            .px(px(sp::XL2))
            .opacity(if archive || (glob && !on) { alpha::DIM } else { 1.0 })
            .bg(rgb(if on { pal::SELECTED.get() } else { pal::BG.get() }))
            .test_id(&format!("pk-rfile-{}", e.name))
            .child(checkbox(on, size::ICON, pal::ACCENT.get(), ic::CHECK))
            .child(icon(ic::FILE, size::ICON).text_color(rgb(pal::HINT.get())))
            .child(mono(e.name.clone()).flex_1().min_w(px(0.0)).truncate().text_size(px(font::MD)).text_color(rgb(pal::FG.get())))
            .child(mono(log_core::units::format_bytes(e.size)).flex_none().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())));
        // No tag on the row: a dimmed archive says why when the pointer is on it.
        let row = if archive { row.tooltip(crate::start::tip("An archive: Copy whole reads it, Follow cannot")) } else { row };
        v = v.child(if archive || glob {
            row
        } else {
            row.cursor_pointer().hover_row(on, pal::SELECTED.get()).on_press(move || {
                let mut t = pk.ticks.get();
                match t.iter().position(|x| *x == f2) {
                    Some(i) => {
                        t.remove(i);
                    }
                    None => t.push(f2.clone()),
                }
                pk.ticks.set(t);
            })
        });
    }
    v
}

/// `prod-2:/var/log/api/*.log` with another Device: `prod-3:/var/log/api/*.log`.
fn on_device(q: &str, name: &str) -> String {
    match q.trim().find([':', '$']) {
        Some(i) => format!("{name}{}", &q.trim()[i..]),
        None => format!("{name}:"),
    }
}

/// Devices whose files can be followed (SSH, for now).
pub(crate) fn followable(w: Ws) -> Vec<Device> {
    w.dev.list.get().into_iter().filter(|d| d.kind == device::Kind::Ssh).collect()
}

fn into_text(w: Ws, device: &str) -> String {
    let pk = w.live.pk;
    match pk.into.get().and_then(|id| super::spaces(w).into_iter().find(|(i, _)| *i == id).map(|(_, n)| n)) {
        Some(n) => n,
        None => {
            let taken = w.spaces.with(|v| v.iter().map(|e| e.name.clone()).collect::<Vec<_>>());
            let base = w.pk.opt.live_name.get().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| device.to_string());
            format!("a new Live Log Space “{}”", crate::space::numbered(&base, &taken))
        }
    }
}

/// Where Follow can put files of a Device: a new Live Log Space, or any Live
/// Log Space (it follows files on several Devices, this computer's included:
/// `multi-device-live-space`); each says the Devices it follows now.
fn into_opts(w: Ws, _device: &str, seg_ids: bool) -> Vec<crate::picker_ui::Opt> {
    let pk = w.live.pk;
    let into = pk.into.get();
    let mut v = vec![opt("a new Live Log Space", "", into.is_none(), if seg_ids { "pk-live-into-seg-new" } else { "pk-live-into-new" }, move || pk.into.set(None))];
    for (id, name) in super::spaces(w) {
        let on = crate::live_sources::devices_text(&super::devices_of(w, id).iter().map(|d| crate::os_words::shown_device_here(d)).collect::<Vec<_>>());
        v.push(opt(format!("{name} (Live)"), on, into == Some(id), if seg_ids { format!("pk-live-into-seg-{id}") } else { format!("pk-live-into-{id}") }, move || pk.into.set(Some(id))));
    }
    v
}

/// The picker's foot on a Device: what Enter reads, on which Device, from
/// when and into where, each a choice; then Options and Follow (or Copy).
pub fn footer(w: Ws) -> View {
    let o = w.pk.opt;
    let found = targets(w);
    let (device, what, glob) = found.clone().unwrap_or_default();
    let n = what.len();
    let cmd = matches!(what.first(), Some(Follow::Command(_)));
    let copy = o.copy.get() && !cmd;
    let q = w.pk.q.get();
    if device.is_empty() {
        return foot(sentence(vec![view().child(ui("Type a Device's name, then a path: prod-2:/var/log/api/").text_size(px(font::MD)).text_color(rgb(pal::FAINT.get())))]), vec![], vec![]);
    }
    let names = names_of(&what);
    let what_text = if glob {
        let pat = match parse(&q) {
            Some(Typed::Path(_, p)) => p.rsplit('/').next().unwrap_or(&p).to_string(),
            _ => String::new(),
        };
        format!("{pat} — {} now", plural(n, "file"))
    } else if names.len() > 3 {
        format!("{} +{}", names[..3].join(", "), names.len() - 3)
    } else {
        names.join(", ")
    };
    let since = o.since.get();
    let at = o.at.get();
    let parts = if n == 0 {
        Vec::new()
    } else if copy {
        vec![tok(w, "Copy whole", "how", "pk-how"), view().child(ui(what_text).truncate().text_size(px(font::MD)).text_color(rgb(pal::FG.get()))), view().child(ui("from").text_size(px(font::MD)).text_color(rgb(pal::FG2.get()))), tok(w, device.clone(), "on", "pk-on"), view().child(ui("into a new Static Log Space").text_size(px(font::MD)).text_color(rgb(pal::FG2.get())))]
    } else {
        let mut v = vec![tok(w, "Follow", "how", "pk-how"), view().child(ui(what_text).truncate().text_size(px(font::MD)).text_color(rgb(pal::FG.get()))), view().child(ui("on").text_size(px(font::MD)).text_color(rgb(pal::FG2.get()))), tok(w, device.clone(), "on", "pk-on")];
        if !cmd {
            v.push(view().child(ui("from").text_size(px(font::MD)).text_color(rgb(pal::FG2.get()))));
            v.push(tok(w, since.label(&at), "from", "pk-from"));
        }
        v.push(view().child(ui("in").text_size(px(font::MD)).text_color(rgb(pal::FG2.get()))));
        v.push(tok(w, into_text(w, &device), "into", "pk-live-into"));
        v
    };
    let how = if cmd {
        vec![opt("Follow", "live, keeps new lines", true, "pk-how-follow", || {}), opt_off("Copy whole", "a command's output cannot be copied whole", "pk-how-copy")]
    } else {
        vec![opt("Follow", "live, keeps new lines", !copy, "pk-how-follow", move || o.copy.set(false)), opt("Copy whole", "once, as Static", copy, "pk-how-copy", move || o.copy.set(true))]
    };
    let mut on = Vec::new();
    for d in followable(w) {
        let nq = on_device(&q, &d.name);
        let here = d.name == device;
        on.push(opt(d.name.clone(), if here { "this folder".to_string() } else { d.full() }, here, format!("pk-on-{}", d.name), move || crate::picker_ui::nav(w, nq.clone())));
    }
    let from = vec![
        opt("the newest lines", "", since == Since::Newest, "pk-from-newest", move || o.since.set(Since::Newest)),
        opt("the last hour", "", since == Since::Hour, "pk-from-1h", move || o.since.set(Since::Hour)),
        opt("the last 24 h", "", since == Since::Day, "pk-from-24h", move || o.since.set(Since::Day)),
        opt("a time…", "on the file's clock, in Options", since == Since::Time, "pk-from-time", move || {
            o.since.set(Since::Time);
            o.adv.set(true);
        }),
    ];
    let can = n > 0;
    foot(
        sentence(parts),
        vec![options_button(w), go_button(if copy { "Copy" } else { "Follow" }, "pk-follow", can, move || go(w))],
        vec![
            pop_menu(w, "how", 14.0, "pk-how-menu", how),
            pop_menu(w, "on", 140.0, "pk-on-menu", on),
            pop_menu(w, "from", 220.0, "pk-from-menu", from),
            pop_menu(w, "into", 300.0, "pk-live-into-menu", into_opts(w, &device, false)),
        ],
    )
}

/// Options on a Device: Follow or Copy, the Device, the folder and the files
/// apart, from when (Follow) or the Rotated Files too (Copy), into where, the
/// new space's name, and a command instead. Built once per Device and mode:
/// its fields keep their caret while the typed path changes.
pub fn options(w: Ws) -> View {
    let o = w.pk.opt;
    let read = dynamic(move || {
        let copy = o.copy.get();
        seg(vec![
            ("Follow live".into(), !copy, "pk-opt-follow".into(), Rc::new(move || o.copy.set(false)) as Rc<dyn Fn()>),
            ("Copy whole once".into(), copy, "pk-opt-copy".into(), Rc::new(move || o.copy.set(true))),
        ])
    });
    view()
        .gap(px(sp::SM))
        .child(orow("Read", read))
        .child(orow("Devices", device_chips(w)))
        .child(orow("Folder · files", folder_files(w)))
        .child(start_row(w))
        .child(into_row(w))
        .child(name_row(w))
        .child(orow("", command_row(w)))
}

/// The Device, the folder and the file name (or glob) typed in the picker's field.
fn typed_parts(w: Ws) -> (String, String, String) {
    let q = w.pk.q.get();
    match parse(&q) {
        Some(Typed::Path(d, p)) => (d, device::dir_of(if p.is_empty() { "/" } else { &p }), if p.ends_with('/') || p.is_empty() { String::new() } else { p.rsplit('/').next().unwrap_or("").to_string() }),
        Some(Typed::Device(d)) => (d, String::new(), String::new()),
        Some(Typed::Command(d, _)) => (d, String::new(), String::new()),
        None => (String::new(), String::new(), String::new()),
    }
}

/// A chip per Device whose files can be followed; the typed one is chosen.
fn device_chips(w: Ws) -> impl IntoElement {
    // A memo of the typed Device's name: the folder and the file name typed
    // after it do not make the chips again.
    let typed = computed(move || typed_parts(w).0);
    dynamic(move || {
        let cur = typed.get();
        let mut v = view().flex_row().items_center().gap(px(sp::XS));
        for d in followable(w) {
            let here = d.name == cur;
            // Worked out at the press: the chips no longer follow each keystroke.
            let name = d.name.clone();
            v = v.child(
                view()
                    .h(px(size::BTN_SM))
                    .px(px(sp::MD))
                    .flex_row()
                    .items_center()
                    .gap(px(sp::XS))
                    .rounded(px(radius::FULL))
                    .border_1()
                    .border_color(rgb(if here { pal::ACCENT_BORDER.get() } else { pal::LINE.get() }))
                    .bg(rgb(if here { pal::SELECTED.get() } else { pal::BG.get() }))
                    .cursor_pointer()
                    .test_id(&format!("pk-chip-{}", d.name))
                    .on_press(move || crate::picker_ui::nav(w, on_device(&w.pk.q.get_untracked(), &name)))
                    .child(ui(d.name.clone()).text_size(px(font::SM)).text_color(rgb(if here { pal::ACCENT.get() } else { pal::MUTED.get() }))),
            );
        }
        v
    })
}

/// The fields of Options: a folder or a name, and a file name or a time.
const OPT_FIELD_W: f32 = 220.0; // token-ok: a folder or Log Space name field
const OPT_FIELD_SM_W: f32 = 150.0; // token-ok: a file name, glob or time field

/// A mono field of Options, `w_px` wide.
fn opt_field(w_px: f32, label: &'static str, id: &'static str) -> nsh_core::element::Input {
    input().w(px(w_px)).h(px(size::BTN)).px(px(sp::SM)).rounded(px(radius::MD)).border_1().border_color(rgb(pal::LINE.get())).font_family(crate::kit::mono_family()).text_size(px(font::MONO)).label(label).test_id(id)
}

/// The folder and the file name (or glob) apart: each edits the typed path.
fn folder_files(w: Ws) -> View {
    let pk_q = w.pk.q;
    view()
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .child(opt_field(OPT_FIELD_W, "Folder", "pk-opt-folder").value(move || typed_parts(w).1).on_change(move |s: &str| {
            let s = s.to_string();
            let (d, _, f) = typed_parts(w);
            let dir = if s.ends_with('/') || s.is_empty() { s } else { format!("{s}/") };
            pk_q.set(format!("{d}:{dir}{f}"));
        }))
        .child(opt_field(OPT_FIELD_SM_W, "File name or glob", "pk-opt-files").value(move || typed_parts(w).2).on_change(move |s: &str| {
            let (d, dir, _) = typed_parts(w);
            pk_q.set(format!("{d}:{dir}{s}"));
        }))
}

/// Start from (Follow), or Rotated (Copy).
fn start_row(w: Ws) -> impl IntoElement {
    let o = w.pk.opt;
    // An ADB Device's files have no Starting Time and no Rotated Files (openspec adb-files): the row is not there.
    let adb = computed(move || w.dev.get(&typed_parts(w).0).is_some_and(|d| d.kind == device::Kind::Adb));
    dynamic(move || {
        if adb.get() {
            return view();
        }
        if o.copy.get() {
            let rot = o.rot.get();
            let (_, _, _) = typed_parts(w);
            let found: Vec<String> = targets(w).map(|(_, what, _)| what.iter().filter_map(|f| if let Follow::File(p) = f { Some(p.clone()) } else { None }).collect()).unwrap_or_default();
            let extra: Vec<String> = rotated_of(w, &found).iter().map(|p| p.rsplit('/').next().unwrap_or(p).to_string()).collect();
            let hint = if extra.is_empty() { "none here".to_string() } else { extra.join(", ") };
            return orow(
                "Rotated",
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(sp::SM))
                    .cursor_pointer()
                    .test_id("pk-opt-rot")
                    .on_press(move || o.rot.set(!o.rot.get_untracked()))
                    .child(checkbox(rot, size::ICON, pal::ACCENT.get(), ic::CHECK))
                    .child(ui("Also copy rotated files").text_size(px(font::MONO)).text_color(rgb(pal::FG.get())))
                    .child(mono(hint).truncate().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))),
            );
        }
        let since = o.since.get();
        let s = |label: &str, v: Since, id: &str| (label.to_string(), since == v, id.to_string(), Rc::new(move || o.since.set(v)) as Rc<dyn Fn()>);
        let mut row = view().flex_row().items_center().gap(px(sp::MD)).child(seg(vec![s("Newest lines", Since::Newest, "pk-opt-newest"), s("Last 1h", Since::Hour, "pk-opt-1h"), s("Last 24h", Since::Day, "pk-opt-24h"), s("A time…", Since::Time, "pk-opt-time")]));
        if since == Since::Time {
            row = row.child(opt_field(OPT_FIELD_SM_W, "Start from", "pk-opt-at").placeholder("10:00 or 2026-12-12 09:30").value(o.at).on_change(move |t: &str| o.at.set(t.to_string())));
        }
        orow("Start from", row)
    })
}

/// Into: a new Live Log Space or one following this Device (Copy: a new Static one).
fn into_row(w: Ws) -> impl IntoElement {
    let o = w.pk.opt;
    // A memo of the typed Device's name, so the folder and file name typed after it leave the row alone.
    let typed = computed(move || typed_parts(w).0);
    dynamic(move || {
        if o.copy.get() {
            return orow("Into", view().child(ui("a new Static Log Space").text_size(px(font::MONO)).text_color(rgb(pal::FG2.get()))));
        }
        let d = typed.get();
        let items = into_opts(w, &d, true).into_iter().filter(|x| x.ok).take(4).map(|x| (if x.id.ends_with("-new") { "New Log Space".to_string() } else { x.label.trim_end_matches(" (Live)").to_string() }, x.on, x.id, x.pick)).collect();
        orow("Into", seg(items))
    })
}

/// The new Live Log Space's name (Follow into a new one only).
fn name_row(w: Ws) -> impl IntoElement {
    let o = w.pk.opt;
    dynamic(move || {
        let (d, _, _) = untracked(move || typed_parts(w));
        if o.copy.get() || w.live.pk.into.get().is_some() {
            // No new Log Space: the row stays, off, so the rows above keep their places (ticket 20).
            let off = view()
                .w(px(OPT_FIELD_W))
                .h(px(size::BTN))
                .flex_row()
                .items_center()
                .px(px(sp::SM))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .opacity(alpha::DISABLED)
                .test_id("pk-opt-name-off")
                .child(mono(d).truncate().text_color(rgb(pal::FAINT.get())));
            return orow("Name", off);
        }
        orow("Name", opt_field(OPT_FIELD_W, "Log Space name", "pk-opt-name").placeholder(d).value(move || o.live_name.get().unwrap_or_default()).on_change(move |t: &str| o.live_name.set(Some(t.to_string()))))
    })
}

/// "Run a command instead…": the field turns to `device$ `.
fn command_row(w: Ws) -> View {
    let o = w.pk.opt;
    view()
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .h(px(size::ROW_H))
        .cursor_pointer()
        .test_id("pk-opt-command")
        .on_press(move || {
            let (d, _, _) = untracked(move || typed_parts(w));
            o.copy.set(false);
            crate::picker_ui::nav(w, format!("{d}$ "));
            w.pk.field.focus();
        })
        .child(ui("Run a command instead…").text_size(px(font::MONO)).text_color(rgb(pal::ACCENT.get())))
        .child(mono("e.g. journalctl -f").text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
}
