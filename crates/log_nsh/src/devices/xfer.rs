//! What Files does with many files at once: the Transfer queue of each
//! Device (at most "Files copied at once" files copy at a time, the others wait),
//! a folder as one Transfer row, Cancel, names that clash asked about
//! ([`Clash`]), and the walk of a recursive Delete.

use super::*;
use super::files_view::{free_local, keep_both_name, local_name};
use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;

/// The most files "Files copied at once" may set.
pub const MAX_AT_ONCE: u64 = 8;

/// The most files one Device copies at once (Settings › Live & remote ›
/// Devices, 1 to 8, 4 by default); the others wait their turn.
fn at_once(w: Ws) -> usize {
    w.set.prefs.with_untracked(|p| p.number(crate::prefs::XFER_AT_ONCE)).clamp(1, MAX_AT_ONCE) as usize
}

/// One file to copy, as part of the Transfer row `tid`.
struct Job {
    tid: u64,
    seq: u64,
    up: bool,
    local: PathBuf,
    remote: String,
    /// Its size when known beforehand (a folder's files): the row's total.
    size: u64,
    /// Install APK…: `local` is installed on the Device, not copied (`remote` is not used).
    install: bool,
}

#[derive(Default)]
struct Queue {
    running: usize,
    waiting: VecDeque<Job>,
}

/// What a Transfer row does when it ends: where it saved, or why not.
pub type Done = Box<dyn FnOnce(Result<PathBuf, String>)>;

/// What a Transfer row holds that cannot sit in a signal.
#[derive(Default)]
struct RowSide {
    stop: Arc<AtomicBool>,
    /// Bytes copied so far of each file running (a folder's row).
    parts: HashMap<u64, u64>,
    /// Bytes of the files ended.
    base: u64,
    first_error: Option<String>,
    done: Option<Done>,
    /// Where a download of a folder goes; for a file, the file.
    root: PathBuf,
    /// When the row's bytes were last shown (a folder's row: about 10 a second).
    shown_ms: u64,
}

/// What Retry of an ended row copies again: the files that failed
/// (up, local, remote, size), and where the row saved.
#[derive(Default)]
struct Failed {
    files: Vec<(bool, PathBuf, String, u64)>,
    root: PathBuf,
}

/// What an upload row adds when a file was written in place.
pub const IN_PLACE: &str = "written in place";

/// A folder's row shows its bytes at most this often.
const SHOW_EVERY_MS: u64 = 100;

thread_local! {
    static QUEUES: RefCell<HashMap<String, Queue>> = RefCell::new(HashMap::new());
    static ROWS: RefCell<HashMap<u64, RowSide>> = RefCell::new(HashMap::new());
    static SEQ: Cell<u64> = const { Cell::new(1) };
    /// The files of each ended Transfer row that failed, for Retry.
    static FAILED: RefCell<HashMap<u64, Failed>> = RefCell::new(HashMap::new());
    /// A recursive Delete running, by Device: its Cancel.
    static DELETING: RefCell<HashMap<String, Arc<AtomicBool>>> = RefCell::new(HashMap::new());
}

fn row<R>(tid: u64, f: impl FnOnce(&mut RowSide) -> R) -> R {
    ROWS.with(|r| f(r.borrow_mut().entry(tid).or_default()))
}

/// Adds a Transfer row (waiting until its first file starts): `files` is
/// the count of a folder's files, None for one file.
fn add_row(w: Ws, name: &str, up: bool, what: String, files: Option<usize>, total: u64, root: PathBuf, done: Done) -> u64 {
    let id = w.dev.next_transfer.get_untracked();
    w.dev.next_transfer.set(id + 1);
    row(id, |r| {
        r.root = root;
        r.done = Some(done);
    });
    // Appended: the rows already there do not move (ticket 23, row 11).
    w.dev.update(name, |rt| {
        rt.transfers.push(Transfer { id, up, what, total, files: files.map(|n| (0, n)), waiting: true, started_ms: now_ms(), ..Transfer::default() })
    });
    if files == Some(0) {
        end_row(w, name, id, Ok(()));
    }
    id
}

fn queue(w: Ws, name: &str, jobs: Vec<Job>) {
    QUEUES.with(|q| q.borrow_mut().entry(name.to_string()).or_default().waiting.extend(jobs));
    pump(w, name);
}

fn job(tid: u64, up: bool, local: PathBuf, remote: String, size: u64) -> Job {
    let seq = SEQ.with(|s| {
        let v = s.get();
        s.set(v + 1);
        v
    });
    Job { tid, seq, up, local, remote, size, install: false }
}

/// What a failed install says: the device's reason, then the hint for a
/// reason a setting of the phone causes (`INSTALL_FAILED_USER_RESTRICTED`:
/// Xiaomi's "Install via USB"), none for the others.
fn install_words(reason: &str) -> String {
    match log_core::adb::install::hint(reason) {
        Some(hint) => format!("{reason} — {hint}"),
        None => reason.to_string(),
    }
}

/// Starts waiting files while fewer than [`at_once`] run.
fn pump(w: Ws, name: &str) {
    let max = at_once(w);
    loop {
        let next = QUEUES.with(|q| {
            let mut q = q.borrow_mut();
            let q = q.entry(name.to_string()).or_default();
            if q.running >= max {
                return None;
            }
            let j = q.waiting.pop_front()?;
            q.running += 1;
            Some(j)
        });
        let Some(j) = next else { return };
        start(w, name, j);
    }
}

fn start(w: Ws, name: &str, j: Job) {
    let Some(d) = w.dev.get(name) else {
        QUEUES.with(|q| q.borrow_mut().entry(name.to_string()).or_default().running -= 1);
        return;
    };
    let (tid, seq, size) = (j.tid, j.seq, j.size);
    w.dev.update(name, |rt| {
        if let Some(t) = rt.transfers.iter_mut().find(|t| t.id == tid && t.waiting) {
            t.waiting = false;
            t.started_ms = now_ms();
        }
    });
    let stop = row(tid, |r| r.stop.clone());
    let (ptx, mut prx) = mpsc::unbounded_channel::<(u64, u64)>();
    let name = name.to_string();
    w.root.run(|| {
        let n2 = name.clone();
        spawn(async move {
            while let Some((done, total)) = prx.recv().await {
                progressed(w, &n2, tid, seq, done, total);
            }
        });
        spawn(async move {
            let Job { up, local, remote: remote_path, install, .. } = j;
            let (l2, r2) = (local.clone(), remote_path.clone());
            let r = blocking(move || {
                // About ten writes a second at most: each one wakes every reader of `w.dev.rt`,
                // and a bar does not need every 256 KB chunk. The last one always goes.
                let last = std::sync::Mutex::new(None::<std::time::Instant>);
                let progress = move |a: u64, b: u64| {
                    let mut last = last.lock().unwrap();
                    let now = std::time::Instant::now();
                    if a < b && matches!(*last, Some(t) if now.duration_since(t) < Duration::from_millis(100)) {
                        return;
                    }
                    *last = Some(now);
                    let _ = ptx.send((a, b));
                };
                let remote = device::remote();
                // Ok(true): written in place (no `.part` file could be made beside it).
                if install {
                    // The word it ends with ("Installed") is the row's own: only a refusal is kept.
                    remote.install(&d, &l2, &progress, &stop).map(|_| false)
                } else if up {
                    remote.upload(&d, &l2, &r2, &progress, &stop).map(|w| w == device::Wrote::InPlace)
                } else {
                    device::download_until(&*remote, &d, &r2, &l2, &progress, &stop).map(|()| false)
                }
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
            // The device's reason, with the hint a setting of the phone calls for.
            let r = if install { r.map_err(|e| if e == device::CANCELLED { e } else { install_words(&e) }) } else { r };
            if let Err(e) = &r {
                if e != device::CANCELLED {
                    let op = if install { "install" } else if up { "upload" } else { "download" };
                    log::warn!("{op} file failed: {remote_path} (Device {name}, local {}): {e}", local.display());
                }
            }
            QUEUES.with(|q| q.borrow_mut().entry(name.clone()).or_default().running -= 1);
            if r == Ok(true) {
                w.dev.update(&name, |rt| {
                    if let Some(t) = rt.transfers.iter_mut().find(|t| t.id == tid) {
                        t.note = IN_PLACE.to_string();
                    }
                });
            }
            let r = r.map(|_| ());
            // An install is not copied again by Retry: the files are not copies.
            if !install && r.as_ref().is_err_and(|e| e != device::CANCELLED) {
                FAILED.with(|f| f.borrow_mut().entry(tid).or_default().files.push((up, local, remote_path, size)));
            }
            file_ended(w, &name, tid, seq, size, r);
            pump(w, &name);
        })
    });
}

fn progressed(w: Ws, name: &str, tid: u64, seq: u64, done: u64, total: u64) {
    let folder = w.dev.rt_with(name, |rt| rt.transfers.iter().find(|t| t.id == tid).map(|t| t.files.is_some()));
    let Some(folder) = folder else { return };
    let sum = folder.then(|| {
        row(tid, |r| {
            r.parts.insert(seq, done);
            let now = now_ms();
            if now.saturating_sub(r.shown_ms) < SHOW_EVERY_MS {
                return None;
            }
            r.shown_ms = now;
            Some(r.base + r.parts.values().sum::<u64>())
        })
    });
    // A folder's row between two shows: nothing to show yet.
    if folder && sum.flatten().is_none() {
        return;
    }
    let sum = sum.flatten();
    w.dev.update(name, |rt| {
        if let Some(t) = rt.transfers.iter_mut().find(|t| t.id == tid && !t.finished) {
            match sum {
                Some(s) => t.done = s,
                None => {
                    t.done = done;
                    t.total = total;
                }
            }
        }
    });
}

fn file_ended(w: Ws, name: &str, tid: u64, seq: u64, size: u64, r: Result<(), String>) {
    let Some(t) = w.dev.rt_with(name, |rt| rt.transfers.iter().find(|t| t.id == tid).cloned()) else { return };
    if t.finished {
        // Cancelled meanwhile.
        return;
    }
    let Some((done, total)) = t.files else {
        end_row(w, name, tid, r);
        return;
    };
    let base = row(tid, |rs| {
        rs.parts.remove(&seq);
        rs.base += size;
        if let Err(e) = &r {
            rs.first_error.get_or_insert(e.clone());
        }
        rs.base + rs.parts.values().sum::<u64>()
    });
    let failed = t.failed + usize::from(r.is_err());
    w.dev.update(name, |rt| {
        if let Some(t) = rt.transfers.iter_mut().find(|t| t.id == tid) {
            t.files = Some((done + 1, total));
            t.failed = failed;
            t.done = base;
        }
    });
    if done + 1 == total {
        let res = match row(tid, |rs| rs.first_error.clone()) {
            Some(e) => Err(format!("{failed} of {total} files failed: {e}")),
            None => Ok(()),
        };
        end_row(w, name, tid, res);
    }
}

fn end_row(w: Ws, name: &str, tid: u64, r: Result<(), String>) {
    let side = ROWS.with(|rows| rows.borrow_mut().remove(&tid)).unwrap_or_default();
    if r.is_ok() || r.as_ref().is_err_and(|e| e == device::CANCELLED) {
        FAILED.with(|f| f.borrow_mut().remove(&tid));
    } else {
        FAILED.with(|f| f.borrow_mut().entry(tid).or_default().root = side.root.clone());
    }
    let up = w.dev.rt_with(name, |rt| rt.transfers.iter().find(|t| t.id == tid).map(|t| t.up)).unwrap_or(true);
    let cancelled = r.as_ref().is_err_and(|e| e == device::CANCELLED);
    w.dev.update(name, |rt| {
        if let Some(t) = rt.transfers.iter_mut().find(|t| t.id == tid) {
            t.finished = true;
            t.waiting = false;
            t.cancelled = cancelled;
            t.error = r.as_ref().err().filter(|_| !cancelled).cloned();
            t.saved = (!up && r.is_ok()).then(|| side.root.clone());
        }
    });
    if let Some(done) = side.done {
        done(r.map(|()| side.root));
    }
}

/// Cancels the Transfer row `tid`: its waiting files are dropped, those
/// running stop soon; the files already copied stay.
pub fn cancel(w: Ws, name: &str, tid: u64) {
    let running = w.dev.rt_with(name, |rt| rt.transfers.iter().any(|t| t.id == tid && !t.finished));
    if !running {
        return;
    }
    row(tid, |r| r.stop.store(true, Ordering::SeqCst));
    QUEUES.with(|q| {
        if let Some(q) = q.borrow_mut().get_mut(name) {
            q.waiting.retain(|j| j.tid != tid);
        }
    });
    end_row(w, name, tid, Err(device::CANCELLED.into()));
}

/// × of the Transfer row `tid`: a running or waiting one is cancelled
/// first (the files already copied stay), then the row goes.
pub fn close(w: Ws, name: &str, tid: u64) {
    cancel(w, name, tid);
    FAILED.with(|f| f.borrow_mut().remove(&tid));
    w.dev.update(name, |rt| rt.transfers.retain(|t| t.id != tid));
}

/// Whether Retry can copy again the files of the ended row `tid` that failed.
pub fn can_retry(tid: u64) -> bool {
    FAILED.with(|f| f.borrow().get(&tid).is_some_and(|x| !x.files.is_empty()))
}

/// Retry of a Failed row: only its files that failed are copied again, in
/// the same row (those copied stay as they are).
pub fn retry(w: Ws, name: &str, tid: u64) {
    let Some(failed) = FAILED.with(|f| f.borrow_mut().remove(&tid)) else { return };
    if failed.files.is_empty() {
        return;
    }
    let again: u64 = failed.files.iter().map(|f| f.3).sum();
    let k = failed.files.len();
    let Some(t) = w.dev.rt_with(name, |rt| rt.transfers.iter().find(|t| t.id == tid).cloned()) else { return };
    let base = t.done.saturating_sub(again);
    let (n, what) = (name.to_string(), t.what.clone());
    row(tid, |r| {
        r.root = failed.root.clone();
        r.base = if t.files.is_some() { base } else { 0 };
        r.done = Some(Box::new(move |res: Result<PathBuf, String>| match res {
            Ok(_) => w.say(format!("Copied again: {what}")),
            Err(e) if e == device::CANCELLED => {}
            Err(e) => w.say(format!("Could not copy {what} again: {e}")),
        }));
    });
    w.dev.update(&n, |rt| {
        if let Some(t) = rt.transfers.iter_mut().find(|t| t.id == tid) {
            t.finished = false;
            t.waiting = true;
            t.cancelled = false;
            t.error = None;
            t.saved = None;
            t.failed = 0;
            t.started_ms = now_ms();
            match &mut t.files {
                Some((d, total)) => {
                    *d = total.saturating_sub(k);
                    t.done = base;
                }
                None => {
                    t.done = 0;
                    t.total = 0;
                }
            }
        }
    });
    let jobs = failed.files.into_iter().map(|(up, l, r, s)| job(tid, up, l, r, s)).collect();
    queue(w, name, jobs);
}

/// One file, as its own Transfer row.
pub fn file(w: Ws, name: &str, up: bool, local: PathBuf, remote_path: String, then: impl FnOnce(Result<PathBuf, String>) + 'static) {
    let what = if up {
        format!("{} → {name}:{}", local_name(&local.display().to_string()), device::dir_of(&remote_path))
    } else {
        // The file as saved: a download may get another name than it has on the Device.
        format!("{name}:{remote_path} → {}", local.display())
    };
    let tid = add_row(w, name, up, what, None, 0, local.clone(), Box::new(then));
    queue(w, name, vec![job(tid, up, local, remote_path, 0)]);
}

/// Install APK…: each `.apk` of `paths` (files of this computer) is its own
/// Transfer row "Install shop.apk", its progress the bytes sent, ending
/// "Installed" or the device's reason. Cancel stops it. Over ADB only.
pub fn install(w: Ws, name: &str, paths: Vec<PathBuf>) {
    let Some(d) = w.dev.get(name) else { return };
    if d.kind != Kind::Adb {
        w.say(format!("{name} cannot install apps"));
        return;
    }
    let (apks, others): (Vec<PathBuf>, Vec<PathBuf>) = paths.into_iter().partition(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("apk")));
    if !others.is_empty() {
        let names: Vec<String> = others.iter().map(|p| base(&p.display().to_string())).collect();
        w.say(format!("Install APK… takes .apk files: not {}", names.join(", ")));
    }
    for local in apks {
        let file = base(&local.display().to_string());
        let (n, f) = (name.to_string(), file.clone());
        let done: Done = Box::new(move |r| match r {
            Ok(_) => w.say(format!("Installed {f} on {n}")),
            Err(e) if e == device::CANCELLED => {}
            Err(e) => w.say(format!("Could not install {f} on {n}: {e}")),
        });
        let total = std::fs::metadata(&local).map(|m| m.len()).unwrap_or(0);
        let tid = add_row(w, name, true, format!("Install {file}"), None, total, local.clone(), done);
        w.dev.update(name, |rt| {
            if let Some(t) = rt.transfers.iter_mut().find(|t| t.id == tid) {
                t.install = true;
            }
        });
        let mut j = job(tid, true, local, String::new(), 0);
        j.install = true;
        queue(w, name, vec![j]);
    }
}

/// A folder's files, as one Transfer row: `files` are (local, remote, size).
fn folder(w: Ws, name: &str, up: bool, what: String, root: PathBuf, files: Vec<(PathBuf, String, u64)>, then: Done) {
    let total: u64 = files.iter().map(|f| f.2).sum();
    let tid = add_row(w, name, up, what, Some(files.len()), total, root, then);
    let jobs = files.into_iter().map(|(l, r, s)| job(tid, up, l, r, s)).collect();
    queue(w, name, jobs);
}

/// Whether the Device `name` copies files now.
pub fn busy(name: &str) -> bool {
    QUEUES.with(|q| q.borrow().get(name).is_some_and(|q| q.running > 0 || !q.waiting.is_empty()))
}

// ----- name clashes -----------------------------------------------------------

/// A file whose name is already taken where it goes.
#[derive(Clone, PartialEq, Debug)]
pub struct ClashItem {
    pub up: bool,
    pub local: PathBuf,
    pub remote: String,
    /// The Device's copy: its size and when it was changed (seconds), when known.
    pub remote_meta: Option<(u64, Option<u64>)>,
}

impl ClashItem {
    /// Its name, and the folder it goes to.
    pub fn place(&self) -> (String, String) {
        if self.up {
            (base(&self.remote), device::dir_of(&self.remote))
        } else {
            let n = self.local.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            (n, crate::picker::tilde(self.local.parent().unwrap_or(Path::new("/"))))
        }
    }
}

/// What to do with a name that clashes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    Overwrite,
    Skip,
    KeepBoth,
}

/// Answers the first clash asked (every one with `all`).
pub fn answer_clash(w: Ws, name: &str, choice: Choice, all: bool) {
    let mut items = Vec::new();
    w.dev.update(name, |rt| {
        let n = if all { rt.clashes.len() } else { 1.min(rt.clashes.len()) };
        items = rt.clashes.drain(..n).collect();
    });
    if choice == Choice::Skip || items.is_empty() {
        return;
    }
    let Some(d) = w.dev.get(name) else { return };
    let n = name.to_string();
    w.root.run(|| {
        spawn(async move {
            let jobs = blocking(move || {
                items
                    .into_iter()
                    .map(|mut it| {
                        if choice == Choice::KeepBoth {
                            if it.up {
                                let dir = device::dir_of(&it.remote);
                                let r = device::remote();
                                let free = keep_both_name(&base(&it.remote), |c| r.exists(&d, &format!("{dir}{c}")).unwrap_or(true));
                                it.remote = format!("{dir}{free}");
                            } else if let (Some(dir), Some(fname)) = (it.local.parent(), it.local.file_name()) {
                                it.local = dir.join(keep_both_name(&fname.to_string_lossy(), |c| dir.join(c).exists()));
                            }
                        }
                        it
                    })
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default();
            for it in jobs {
                let (n2, dir) = (n.clone(), device::dir_of(&it.remote));
                let up = it.up;
                file(w, &n, it.up, it.local, it.remote, move |r| ended_one(w, &n2, up, &dir, r));
            }
        })
    });
}

/// After a file of an upload or a Download to…: the list shows it, or the note says why not.
fn ended_one(w: Ws, name: &str, up: bool, dir: &str, r: Result<PathBuf, String>) {
    match r {
        Ok(p) if !up => w.say(format!("Saved {}", crate::picker::tilde(&p))),
        Ok(_) => {
            if w.dev.rt_of(name).dir == dir {
                list(w, name, &w.dev.rt_of(name).path);
            }
        }
        Err(e) if e == device::CANCELLED => {}
        Err(e) => w.say(format!("Could not {} {}: {e}", if up { "upload" } else { "download" }, base(dir))),
    }
}

// ----- uploads ------------------------------------------------------------------

/// What an upload of a folder of this computer makes: its folders (relative,
/// ending in `/`, a folder before what it holds) and files (relative path, size).
fn local_tree(top: &Path) -> (Vec<String>, Vec<(String, u64)>) {
    let (mut dirs, mut files) = (Vec::new(), Vec::new());
    let mut todo = vec![(top.to_path_buf(), String::new())];
    while let Some((dir, rel)) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut sub = Vec::new();
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let n = e.file_name().to_string_lossy().into_owned();
            // A link to a folder is not gone into (it may lead back up); a link to a file is copied.
            let Ok(ft) = e.file_type() else { continue };
            let meta = std::fs::metadata(e.path());
            if ft.is_dir() {
                dirs.push(format!("{rel}{n}/"));
                sub.push((e.path(), format!("{rel}{n}/")));
            } else if let Some(m) = meta.ok().filter(|m| m.is_file()) {
                files.push((format!("{rel}{n}"), m.len()));
            }
        }
        todo.extend(sub.into_iter().rev());
    }
    (dirs, files)
}

/// Uploads files and folders of this computer into the folder `dir` of the
/// Device (ending in `/`). A folder is copied whole, as one Transfer row; a
/// folder already there is merged. A file whose name is taken is asked about.
pub fn upload(w: Ws, name: &str, paths: Vec<PathBuf>, dir: String) {
    let Some(d) = w.dev.get(name) else { return };
    let n = name.to_string();
    w.dev.update(name, |rt| rt.dropping = false);
    if paths.is_empty() {
        return;
    }
    w.say(format!("Uploading {} to {name}:{dir}", crate::kit::plural(paths.len(), "item")));
    w.root.run(|| {
        spawn(async move {
            let d2 = dir.clone();
            // Planned off the UI thread: listing the Device and making folders take round trips.
            let plan = blocking(move || {
                let r = device::remote();
                let mut singles = Vec::new();
                let mut folders = Vec::new();
                let mut clashes = Vec::new();
                // What the folder holds now: a name taken, and its size and time.
                let here: Vec<FileEntry> = r.list(&d, &d2).unwrap_or_default();
                for p in paths {
                    let b = local_name(&p.display().to_string());
                    if p.is_dir() {
                        let top = format!("{d2}{b}/");
                        let (dirs, files) = local_tree(&p);
                        let there: std::collections::HashMap<String, FileEntry> = if r.exists(&d, &top).unwrap_or(false) { r.walk(&d, &top).unwrap_or_default().into_iter().collect() } else { Default::default() };
                        let mut errs = Vec::new();
                        if !r.exists(&d, &top).unwrap_or(false) {
                            if let Err(e) = r.mkdir(&d, &top) {
                                errs.push(e);
                            }
                        }
                        for sub in dirs.iter().filter(|s| !there.contains_key(*s)) {
                            if let Err(e) = r.mkdir(&d, &format!("{top}{sub}")) {
                                errs.push(e);
                            }
                        }
                        let mut go = Vec::new();
                        for (rel, size) in files {
                            let (local, remote) = (p.join(&rel), format!("{top}{rel}"));
                            if let Some(e) = there.get(&rel) {
                                clashes.push(ClashItem { up: true, local, remote, remote_meta: Some((e.size, e.modified)) });
                            } else {
                                go.push((local, remote, size));
                            }
                        }
                        // The folders' times, set once their files are in (innermost first).
                        let mut times: Vec<(String, u64)> = dirs.iter().filter_map(|sub| device::local_meta(&p.join(sub.trim_end_matches('/'))).0.map(|t| (format!("{top}{sub}"), t))).collect();
                        times.sort_by_key(|(path, _)| std::cmp::Reverse(path.matches('/').count()));
                        if let Some(t) = device::local_meta(&p).0 {
                            times.push((top.clone(), t));
                        }
                        folders.push((p.clone(), top, go, errs.into_iter().next(), times));
                    } else {
                        let remote = format!("{d2}{b}");
                        if let Some(e) = here.iter().find(|e| e.name == b && !e.is_dir) {
                            clashes.push(ClashItem { up: true, local: p, remote, remote_meta: Some((e.size, e.modified)) });
                        } else {
                            singles.push((p, remote));
                        }
                    }
                }
                (singles, folders, clashes)
            })
            .await;
            let Ok((singles, folders, clashes)) = plan else { return };
            for (local, remote) in singles {
                let n2 = n.clone();
                let dir = dir.clone();
                file(w, &n, true, local, remote, move |r| ended_one(w, &n2, true, &dir, r));
            }
            for (local, top, files, err, times) in folders {
                if let Some(e) = err {
                    w.say(format!("Could not make {top}: {e}"));
                }
                let what = format!("{}/ → {n}:{}", local_name(&local.display().to_string()), dir);
                let (n2, dir2) = (n.clone(), dir.clone());
                folder(w, &n, true, what, local, files, Box::new(move |r| {
                    if r.as_ref().is_err_and(|e| e == device::CANCELLED) {
                        return ended_one(w, &n2, true, &dir2, r);
                    }
                    let (n3, dir3) = (n2.clone(), dir2.clone());
                    let Some(d) = w.dev.get(&n2) else { return };
                    w.root.run(|| {
                        spawn(async move {
                            let _ = blocking(move || {
                                let remote = device::remote();
                                for (path, t) in times {
                                    if let Err(e) = remote.set_mtime(&d, &path, t) {
                                        log::debug!("could not set the time of {path}: {e}");
                                    }
                                }
                            })
                            .await;
                            ended_one(w, &n3, true, &dir3, r.map(|_| PathBuf::new()));
                        })
                    });
                }));
            }
            if !clashes.is_empty() {
                w.dev.update(&n, |rt| rt.clashes.extend(clashes));
                set_list_focus(w.dev, &n, true);
            }
            if w.dev.rt_of(&n).dir == dir {
                list(w, &n, &w.dev.rt_of(&n).path);
            }
        })
    });
}

// ----- downloads ----------------------------------------------------------------

/// Downloads the files and folders `items` (full paths, a folder ending in
/// `/`) of the Device. `to` None: into `<Download folder>/<Device>/`, each
/// under a name nothing there has. `to` Some (Download to…): into that folder, a
/// name already there asked about, a folder there merged.
pub fn download(w: Ws, name: &str, items: Vec<String>, to: Option<PathBuf>) {
    let Some(d) = w.dev.get(name) else { return };
    let ask = to.is_some();
    // A quick download goes to a folder of the Device's own in the Download folder.
    let to = to.unwrap_or_else(|| super::downloads_dir().join(super::files_view::folder_name(name)));
    let (files, dirs): (Vec<String>, Vec<String>) = items.into_iter().partition(|p| !p.ends_with('/'));
    // Files: one row each, as before.
    let targets = if ask { files.iter().map(|f| to.join(base(f))).collect() } else { super::targets_numbered(&to, &files) };
    let mut clashes = Vec::new();
    for (f, local) in files.into_iter().zip(targets) {
        if ask && local.exists() {
            // The file's size and time, from the folder Files shows when it is that one.
            let meta = w.dev.rt_with(name, |rt| match &rt.entries {
                Some(Ok(v)) if device::dir_of(&f) == rt.dir => v.iter().find(|e| e.name == base(&f)).map(|e| (e.size, e.modified)),
                _ => None,
            });
            clashes.push(ClashItem { up: false, local, remote: f, remote_meta: meta });
            continue;
        }
        let (n, from) = (name.to_string(), f.clone());
        let l2 = local.clone();
        file(w, name, false, local, f, move |r| {
            super::download_ended(&l2);
            match r {
                Ok(saved) => w.say(format!("Saved {n}:{from} as {}", crate::picker::tilde(&saved))),
                Err(e) if e == device::CANCELLED => {}
                Err(e) => w.say(format!("Could not download {}: {e}", base(&from))),
            }
        });
    }
    if !clashes.is_empty() {
        w.dev.update(name, |rt| rt.clashes.extend(clashes));
        set_list_focus(w.dev, name, true);
    }
    if dirs.is_empty() {
        return;
    }
    let n = name.to_string();
    w.root.run(|| {
        spawn(async move {
            let to2 = to.clone();
            let plan = blocking(move || {
                let r = device::remote();
                dirs.into_iter()
                    .map(|top| {
                        let b = base(&top);
                        let root = if ask { to2.join(&b) } else { free_local(&to2, &b) };
                        let tree = r.walk(&d, &top);
                        let mut go = Vec::new();
                        let mut clashes = Vec::new();
                        let mut times: Vec<(PathBuf, u64)> = Vec::new();
                        let made = std::fs::create_dir_all(&root);
                        if let Ok(tree) = &tree {
                            for (rel, e) in tree {
                                let local = root.join(rel.trim_end_matches('/'));
                                if e.is_dir {
                                    let _ = std::fs::create_dir_all(&local);
                                    if let Some(t) = e.modified {
                                        times.push((local.clone(), t));
                                    }
                                } else if ask && local.exists() {
                                    clashes.push(ClashItem { up: false, local, remote: format!("{top}{rel}"), remote_meta: Some((e.size, e.modified)) });
                                } else {
                                    go.push((local, format!("{top}{rel}"), e.size));
                                }
                            }
                        }
                        let err = tree.err().or(made.err().map(|e| e.to_string()));
                        // Innermost first: a file written into a folder changes its time.
                        times.sort_by_key(|(p, _)| std::cmp::Reverse(p.components().count()));
                        (top, root, go, clashes, err, times)
                    })
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default();
            for (top, root, go, clashes, err, times) in plan {
                if let Some(e) = err {
                    w.say(format!("Could not download {}: {e}", base(&top)));
                    continue;
                }
                let what = format!("{n}:{top} → {}", crate::picker::tilde(&root));
                let (n2, top2) = (n.clone(), top.clone());
                folder(w, &n, false, what, root, go, Box::new(move |r| match r {
                    Ok(saved) => {
                        for (p, t) in &times {
                            device::set_local_mtime(p, *t);
                        }
                        w.say(format!("Saved {n2}:{top2} as {}", crate::picker::tilde(&saved)))
                    }
                    Err(e) if e == device::CANCELLED => {}
                    Err(e) => w.say(format!("Could not download {}: {e}", base(&top2))),
                }));
                if !clashes.is_empty() {
                    w.dev.update(&n, |rt| rt.clashes.extend(clashes));
                set_list_focus(w.dev, &n, true);
                }
            }
        })
    });
}

// ----- delete ----------------------------------------------------

/// How many files and folders are under the folders `dirs` (full paths
/// ending in `/`), the folders themselves counted: what Delete asks about.
pub fn count(w: Ws, name: &str, dirs: Vec<String>, into: Signal<Option<(usize, usize)>>) {
    let Some(d) = w.dev.get(name) else { return };
    w.root.run(|| {
        spawn(async move {
            let counted = blocking(move || {
                let r = device::remote();
                let (mut files, mut folders) = (0, 0);
                for top in dirs {
                    folders += 1;
                    for (_, e) in r.walk(&d, &top)? {
                        if e.is_dir && e.link.is_none() { folders += 1 } else { files += 1 }
                    }
                }
                Ok::<_, String>((files, folders))
            })
            .await;
            if let Ok(Ok(c)) = counted {
                into.set(Some(c));
            }
        })
    });
}

/// Deletes files and folders (`(full path, is folder)`): a folder with all
/// it holds, files first, then folders from the inside out. One that cannot
/// be deleted does not stop the others; the note says how many and why.
pub fn delete(w: Ws, name: &str, items: Vec<(String, bool)>) {
    let Some(d) = w.dev.get(name) else { return };
    let n = name.to_string();
    let stop = Arc::new(AtomicBool::new(false));
    DELETING.with(|m| m.borrow_mut().insert(name.to_string(), stop.clone()));
    let (ptx, mut prx) = mpsc::unbounded_channel::<(usize, usize)>();
    w.dev.update(name, |rt| rt.deleting = Some((0, items.len())));
    w.root.run(|| {
        let n2 = n.clone();
        spawn(async move {
            while let Some(p) = prx.recv().await {
                w.dev.update(&n2, |rt| {
                    if rt.deleting.is_some() {
                        rt.deleting = Some(p);
                    }
                });
            }
        });
        spawn(async move {
            let r = blocking(move || {
                let r = device::remote();
                // Every path to delete, in an order that empties a folder before it goes.
                let mut order: Vec<(String, bool)> = Vec::new();
                for (p, is_dir) in items {
                    if is_dir {
                        let top = format!("{}/", p.trim_end_matches('/'));
                        let tree = match r.walk(&d, &top) {
                            Ok(t) => t,
                            Err(e) => return (0, 1, Some(e), false),
                        };
                        let (dirs, files): (Vec<_>, Vec<_>) = tree.into_iter().partition(|(_, e)| e.is_dir && e.link.is_none());
                        order.extend(files.into_iter().map(|(rel, _)| (format!("{top}{}", rel.trim_end_matches('/')), false)));
                        // Deepest first.
                        order.extend(dirs.into_iter().rev().map(|(rel, _)| (format!("{top}{rel}"), true)));
                        order.push((top, true));
                    } else {
                        order.push((p, false));
                    }
                }
                let total = order.len();
                let (mut failed, mut first) = (0, None);
                for (i, (p, is_dir)) in order.iter().enumerate() {
                    if stop.load(Ordering::SeqCst) {
                        return (failed, total, first, true);
                    }
                    if let Err(e) = r.delete(&d, p, *is_dir) {
                        // A folder left because something in it stayed is not counted again.
                        if !(*is_dir && failed > 0) {
                            failed += 1;
                            first.get_or_insert(e);
                        }
                    }
                    let _ = ptx.send((i + 1, total));
                }
                (failed, total, first, false)
            })
            .await
            .unwrap_or_else(|e| (1, 1, Some(e.to_string()), false));
            DELETING.with(|m| m.borrow_mut().remove(&n));
            let (failed, total, first, stopped) = r;
            w.dev.update(&n, |rt| {
                rt.deleting = None;
                rt.ticks.clear();
            });
            if stopped {
                w.say(format!("Delete stopped on {n}"));
            } else if failed > 0 {
                w.say(format!("{} not deleted: {}", plural_item(failed), first.unwrap_or_default()));
            } else {
                w.say(format!("Deleted {} on {n}", plural_item(total)));
            }
            list(w, &n, &w.dev.rt_of(&n).path);
        })
    });
}

fn plural_item(n: usize) -> String {
    crate::kit::plural(n, "item")
}

/// Stops a Delete running on the Device `name`.
pub fn stop_delete(name: &str) {
    DELETING.with(|m| {
        if let Some(s) = m.borrow().get(name) {
            s.store(true, Ordering::SeqCst);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::install_words;

    #[test]
    fn a_failed_install_says_the_reason_then_its_hint_when_there_is_one() {
        assert_eq!(
            install_words("INSTALL_FAILED_USER_RESTRICTED: Install canceled by user"),
            "INSTALL_FAILED_USER_RESTRICTED: Install canceled by user — On Xiaomi, turn on Developer options \u{203a} Install via USB"
        );
        assert_eq!(install_words("INSTALL_FAILED_OLDER_SDK: Requires newer sdk"), "INSTALL_FAILED_OLDER_SDK: Requires newer sdk");
    }
}
