//! Edit… (openspec files-edit-in-editor): a file of an SSH Device is
//! downloaded into a folder of the app, opened with the editor of this
//! computer, and uploaded again each time it is saved. The app has no
//! editor of its own.
//!
//! - The copy is `<cache>/edit/<Device>/<path on the Device>`: the name and
//!   extension are kept (the system picks its app by them), and two files of
//!   the same name in two folders stay apart.
//! - The app does not know when the editor closes, so it looks at the copy
//!   once a second: a change (time or size) that stays still for 500 ms is
//!   uploaded, over the file on the Device in place (mode and owner stay).
//!   One upload at a time for a file; a change during one is uploaded after.
//! - Before an upload the file on the Device is asked about: another time or
//!   size than when it was downloaded (or last uploaded) is a conflict, and
//!   nothing is written until the answer (Overwrite, Keep server's, Save as).
//! - A change not uploaded is never lost silently: a failed upload keeps the
//!   copy, and `pending.tsv` lists the copies with changes not uploaded, so
//!   the sweep at the next start keeps them and Edit… on the same file takes
//!   them up again.
//! - A session is a row of Transfers ("Editing config.yaml · saved 14:02")
//!   with Stop. It ends on Stop, when its Device disconnects, its tab closes
//!   or the app ends; changes not uploaded are asked about first (Stop, the
//!   tab) or kept (a disconnect).

use super::files_view::keep_both_name;
use super::*;
use crate::device::FileStat;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::time::SystemTime;

/// The folder (in the cache folder) the copies being edited are in.
pub const EDIT_FOLDER: &str = "edit";

/// A file over this many bytes asks before it is edited.
pub const BIG_FILE: u64 = 20 * 1024 * 1024;

/// How often the copy is looked at, and how long a change must stay still
/// before it is uploaded (ms). Tests make them short ([`set_timing`]).
static POLL_MS: AtomicU64 = AtomicU64::new(1000);
static SETTLE_MS: AtomicU64 = AtomicU64::new(500);

/// Looks at the copies every `poll_ms` and uploads a change that stayed
/// still for `settle_ms`. For tests; the app uses 1000 and 500.
pub fn set_timing(poll_ms: u64, settle_ms: u64) {
    POLL_MS.store(poll_ms, Ordering::SeqCst);
    SETTLE_MS.store(settle_ms, Ordering::SeqCst);
}

/// What opens a file: its path and the Editor setting. Tests give one that
/// notes the path instead of starting an app.
type Opener = Arc<dyn Fn(&Path, &str) -> Result<(), String> + Send + Sync>;

static OPENER: std::sync::Mutex<Option<Opener>> = std::sync::Mutex::new(None);

/// From now on `f` opens the files Edit… makes, instead of the editor of
/// this computer (None: that one again). For tests.
pub fn set_opener(f: Option<Opener>) {
    *OPENER.lock().unwrap() = f;
}

/// What Edit… asks.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum AskKind {
    /// The file changed on the Device since it was downloaded (or last uploaded).
    Conflict,
    /// Stop or closing the tab, with changes not uploaded.
    Unsaved,
}

/// A question about the file `remote` of a Device, waiting for its answer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EditAsk {
    pub remote: String,
    pub kind: AskKind,
}

/// The answers to [`EditAsk`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    /// Conflict: upload over the file on the Device.
    Overwrite,
    /// Conflict: read the Device's file over the copy.
    KeepServers,
    /// Conflict: upload as `name (1).ext` beside it.
    SaveAs,
    /// Unsaved: upload, then stop.
    Upload,
    /// Unsaved: stop, the changes are dropped.
    Discard,
    /// Unsaved: go on editing.
    KeepEditing,
}

/// A copy's time and size: what tells it was saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Sig {
    modified: Option<SystemTime>,
    len: u64,
}

fn sig_of(p: &Path) -> Option<Sig> {
    let m = std::fs::metadata(p).ok()?;
    Some(Sig { modified: m.modified().ok(), len: m.len() })
}

/// One file being edited: (Device, path on the Device).
type Key = (String, String);

struct Session {
    /// Its row in Transfers.
    tid: u64,
    local: PathBuf,
    /// The file on the Device as last known: what a conflict is measured
    /// against (None: it could not be asked, so there is no check).
    server: Option<FileStat>,
    /// The copy as the Device has it (or as the user decided to leave it).
    synced: Option<Sig>,
    /// The copy as last looked at, and when it last changed.
    seen: Option<Sig>,
    changed_ms: u64,
    /// The copy the last upload tried: not tried again until it changes.
    attempted: Option<Sig>,
    /// An upload runs, or a question about it waits.
    busy: bool,
    /// Stop once the changes are uploaded.
    stop_after: bool,
    /// When the last upload ended ("14:02").
    saved_at: Option<String>,
    /// It is in `pending.tsv`.
    pending: bool,
}

impl Session {
    fn unsaved(&self) -> bool {
        self.seen != self.synced
    }
}

thread_local! {
    static SESSIONS: RefCell<BTreeMap<Key, Session>> = RefCell::new(BTreeMap::new());
    /// Files being downloaded to start an Edit.
    static STARTING: RefCell<HashSet<Key>> = RefCell::new(HashSet::new());
    /// Devices whose tab waits for changes to be uploaded before it closes.
    static CLOSING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

fn with<R>(key: &Key, f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    SESSIONS.with(|m| m.borrow_mut().get_mut(key).map(f))
}

fn alive(key: &Key, tid: u64) -> bool {
    SESSIONS.with(|m| m.borrow().get(key).is_some_and(|s| s.tid == tid))
}

fn key_of(name: &str, tid: u64) -> Option<Key> {
    SESSIONS.with(|m| m.borrow().iter().find(|(k, s)| k.0 == name && s.tid == tid).map(|(k, _)| k.clone()))
}

// ----- where the copies are --------------------------------------------------

/// The folder of the copies being edited.
pub fn edit_root() -> PathBuf {
    crate::picker::cache_dir().join(EDIT_FOLDER)
}

/// A name as a file name on every system: what Windows does not allow is `_`.
fn safe(s: &str) -> String {
    s.chars().map(|c| if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '\\') { '_' } else { c }).collect()
}

/// Where the copy of the file `remote` of the Device `device` is: its path
/// under the Device's folder, so two `app.log` of two folders stay apart.
pub fn edit_path(device: &str, remote: &str) -> PathBuf {
    let mut p = edit_root().join(safe(device));
    for part in remote.split('/').filter(|s| !s.is_empty() && *s != "." && *s != "..") {
        p.push(safe(part));
    }
    p
}

/// Removes the empty folders above `file`, up to the edit folder.
fn prune_dirs(file: &Path) {
    let root = edit_root();
    let mut dir = file.parent();
    while let Some(d) = dir {
        if d == root || !d.starts_with(&root) || std::fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
}

// ----- changes not uploaded, kept across runs ----------------------------------

/// A copy with changes not uploaded.
#[derive(Clone, PartialEq, Debug)]
struct Pending {
    device: String,
    remote: String,
    local: PathBuf,
    /// The file on the Device as it was when the copy was taken.
    server: Option<FileStat>,
}

fn pending_file() -> PathBuf {
    edit_root().join("pending.tsv")
}

fn pending_load() -> Vec<Pending> {
    use crate::config_file::unesc;
    let Ok(text) = std::fs::read_to_string(pending_file()) else { return Vec::new() };
    text.lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let (device, remote, local) = (unesc(f.next()?), unesc(f.next()?), PathBuf::from(unesc(f.next()?)));
            let size: Option<u64> = f.next().and_then(|s| s.parse().ok());
            let at: Option<u64> = f.next().and_then(|s| s.parse().ok());
            Some(Pending { device, remote, local, server: size.map(|n| (n, at)) })
        })
        .collect()
}

fn pending_save(v: &[Pending]) {
    use crate::config_file::esc;
    let text: String = v
        .iter()
        .map(|p| {
            let (size, at) = match p.server {
                Some((n, at)) => (n.to_string(), at.map(|a| a.to_string()).unwrap_or_default()),
                None => (String::new(), String::new()),
            };
            format!("{}\t{}\t{}\t{size}\t{at}\n", esc(&p.device), esc(&p.remote), esc(&p.local.display().to_string()))
        })
        .collect();
    if v.is_empty() {
        let _ = std::fs::remove_file(pending_file());
    } else {
        crate::config_file::write_to(&pending_file(), &text);
    }
}

fn pending_put(key: &Key, local: &Path, server: Option<FileStat>) {
    let mut v = pending_load();
    v.retain(|p| !(p.device == key.0 && p.remote == key.1));
    v.push(Pending { device: key.0.clone(), remote: key.1.clone(), local: local.to_path_buf(), server });
    pending_save(&v);
}

fn pending_remove(key: &Key) {
    let mut v = pending_load();
    let n = v.len();
    v.retain(|p| !(p.device == key.0 && p.remote == key.1));
    if v.len() != n {
        pending_save(&v);
    }
}

/// At start: the copies with changes not uploaded stay (and are said), every
/// other file of the edit folder goes. The files go on a thread of their own.
pub fn sweep(w: Ws) {
    let kept: Vec<Pending> = pending_load().into_iter().filter(|p| p.local.is_file()).collect();
    if kept.len() != pending_load().len() {
        pending_save(&kept);
    }
    let keep: HashSet<PathBuf> = kept.iter().map(|p| p.local.clone()).collect();
    std::thread::spawn(move || {
        sweep_dir(&edit_root(), &edit_root(), &keep);
    });
    if !kept.is_empty() {
        let what = kept.iter().map(|p| base(&p.remote)).collect::<Vec<_>>().join(", ");
        w.say(format!("Changes to {what} were not uploaded: kept in {}. Edit… the file again to upload them.", crate::picker::tilde(&edit_root())));
    }
}

/// Deletes the files under `dir` that are not in `keep` (and the folders left empty); `pending.tsv` stays.
fn sweep_dir(root: &Path, dir: &Path, keep: &HashSet<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.filter_map(|e| e.ok()) {
        let path = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            sweep_dir(root, &path, keep);
            let _ = std::fs::remove_dir(&path);
        } else if !(dir == root && e.file_name() == "pending.tsv") && !keep.contains(&path) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

// ----- opening ---------------------------------------------------------------------

/// `text` as words: split on spaces, a pair of quotes (`"` or `'`) keeping
/// what is inside as one word. No shell is involved, so nothing else
/// (`$`, `;`, `|`) means anything.
pub fn split_command(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut cur, mut quote, mut any) = (String::new(), None::<char>, false);
    for c in text.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The program and arguments that open `file` with the Editor setting
/// `editor`: its words, then the file's path. None: the setting is empty,
/// the default app of this computer opens it.
pub fn editor_command(editor: &str, file: &Path) -> Option<(String, Vec<String>)> {
    let mut words = split_command(editor);
    if words.is_empty() {
        return None;
    }
    let program = words.remove(0);
    words.push(file.display().to_string());
    Some((program, words))
}

async fn open_with(editor: &str, file: &Path) -> Result<(), String> {
    let opener = OPENER.lock().unwrap().clone();
    if let Some(f) = opener {
        return f(file, editor);
    }
    match editor_command(editor, file) {
        None => nsh_core::element::open_path(file.to_path_buf()).await,
        Some((program, args)) => {
            let mut child = std::process::Command::new(&program).args(&args).spawn().map_err(|e| format!("{program}: {e}"))?;
            // The editor runs on its own; its end is only waited for, so it is not left a zombie.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(())
        }
    }
}

/// Opens the copy `file` with the Editor setting, or the app of this
/// computer; says so when it could not.
fn open_local(w: Ws, file: PathBuf) {
    let editor = w.set.prefs.with_untracked(|p| p.choice(crate::prefs::EDITOR));
    w.root.run(|| {
        spawn(async move {
            if let Err(e) = open_with(editor.trim(), &file).await {
                w.say(format!("Could not open {}: {e}. Set an Editor in Settings › Live & remote › Devices.", base(&file.display().to_string())));
            }
        })
    });
}

// ----- the session --------------------------------------------------------------------

fn what_of(file: &str, saved_at: Option<&str>) -> String {
    match saved_at {
        Some(t) => format!("Editing {file} · saved {t}"),
        None => format!("Editing {file}"),
    }
}

fn row_set(w: Ws, name: &str, tid: u64, f: impl FnOnce(&mut Transfer)) {
    w.dev.update(name, |rt| {
        if let Some(t) = rt.transfers.iter_mut().find(|t| t.id == tid) {
            f(t);
        }
    });
}

/// Edit…: the file `remote_path` of the SSH Device `name` is downloaded,
/// opened, and uploaded as it is saved. A file already edited is only opened again.
pub fn edit(w: Ws, name: &str, remote_path: &str) {
    let Some(d) = w.dev.get(name) else { return };
    if d.kind != Kind::Ssh {
        w.say(format!("{name} cannot Edit files: only an SSH Device can. Open a copy reads it."));
        return;
    }
    let key: Key = (name.to_string(), remote_path.to_string());
    let local = edit_path(name, remote_path);
    if SESSIONS.with(|m| m.borrow().contains_key(&key)) {
        open_local(w, local);
        return;
    }
    if !STARTING.with(|s| s.borrow_mut().insert(key.clone())) {
        w.say(format!("Still downloading {}", base(remote_path)));
        return;
    }
    // Changes not uploaded last time are taken up again, not read over.
    let resume = pending_load().into_iter().find(|p| p.device == name && p.remote == remote_path && p.local.is_file());
    w.root.run(|| {
        spawn(async move {
            if let Some(p) = resume {
                STARTING.with(|s| s.borrow_mut().remove(&key));
                w.say(format!("Taking up your changes to {} again: uploading them", base(&key.1)));
                begin(w, key, p.local, p.server, false);
                return;
            }
            // Asked before it is read: a change made meanwhile is then a conflict, not lost.
            let (d2, p2) = (d.clone(), key.1.clone());
            let server = blocking(move || device::remote().stat_many(&d2, &[p2]).ok().and_then(|v| v.into_iter().next().flatten())).await.ok().flatten();
            let (n, path) = key.clone();
            xfer::file(w, &n, false, local.clone(), path, move |r| {
                STARTING.with(|s| s.borrow_mut().remove(&key));
                match r {
                    Ok(_) => begin(w, key, local, server, true),
                    Err(e) if e == device::CANCELLED => {}
                    Err(e) => w.say(format!("Could not edit {}: {e}", base(&key.1))),
                }
            });
        })
    });
}

/// The copy is there: its row in Transfers, the editor, and the watch.
/// `fresh`: it was just read from the Device; else it holds changes not uploaded.
fn begin(w: Ws, key: Key, local: PathBuf, server: Option<FileStat>, fresh: bool) {
    if w.dev.get(&key.0).is_none() {
        return;
    }
    let sig = sig_of(&local);
    let tid = w.dev.next_transfer.get_untracked();
    w.dev.next_transfer.set(tid + 1);
    w.dev.update(&key.0, |rt| rt.transfers.push(Transfer { id: tid, up: true, what: what_of(&base(&key.1), None), editing: true, started_ms: now_ms(), ..Transfer::default() }));
    let session = Session {
        tid,
        local: local.clone(),
        server,
        synced: if fresh { sig } else { None },
        seen: sig,
        changed_ms: 0,
        attempted: if fresh { sig } else { None },
        busy: false,
        stop_after: false,
        saved_at: None,
        pending: !fresh,
    };
    SESSIONS.with(|m| m.borrow_mut().insert(key.clone(), session));
    open_local(w, local);
    watch(w, key, tid);
}

fn watch(w: Ws, key: Key, tid: u64) {
    let poll = Duration::from_millis(POLL_MS.load(Ordering::SeqCst));
    w.root.run(|| {
        set_timeout(poll, move || {
            if tick(w, &key, tid) {
                watch(w, key, tid);
            }
        })
    });
}

/// Looks at the copy once. False: the session is over, the watch ends.
fn tick(w: Ws, key: &Key, tid: u64) -> bool {
    let (now, settle) = (now_ms(), SETTLE_MS.load(Ordering::SeqCst));
    let look = SESSIONS.with(|m| {
        let mut m = m.borrow_mut();
        let s = m.get_mut(key).filter(|s| s.tid == tid)?;
        // A copy that is not there for a moment (the editor saves by renaming) is looked at again.
        if let Some(sig) = sig_of(&s.local) {
            if s.seen != Some(sig) {
                s.seen = Some(sig);
                s.changed_ms = now;
            }
        }
        let ready = s.unsaved() && !s.busy && s.seen != s.attempted && now.saturating_sub(s.changed_ms) >= settle;
        let note = (s.unsaved() != s.pending).then(|| (s.unsaved(), s.local.clone(), s.server));
        if let Some((on, _, _)) = &note {
            s.pending = *on;
        }
        Some((ready, note))
    });
    let Some((ready, note)) = look else { return false };
    match note {
        Some((true, local, server)) => pending_put(key, &local, server),
        Some((false, ..)) => pending_remove(key),
        None => {}
    }
    if ready {
        upload_now(w, key.clone(), tid, false);
    }
    true
}

/// What one upload came to.
enum Step {
    /// Written; the file on the Device now (None: not asked).
    Saved(Option<FileStat>),
    /// The file on the Device is not as it was: asked about.
    Changed,
    Failed(String),
}

/// Uploads the copy over the file on the Device, unless the Device's file
/// changed since it was known (`force`: not asked).
fn upload_now(w: Ws, key: Key, tid: u64, force: bool) {
    let Some(d) = w.dev.get(&key.0) else { return };
    let Some((local, server, sig)) = with(&key, |s| {
        s.busy = true;
        s.attempted = s.seen;
        (s.local.clone(), s.server, s.seen)
    }) else {
        return;
    };
    row_set(w, &key.0, tid, |t| {
        t.note = "Uploading…".into();
        t.error = None;
    });
    w.root.run(|| {
        spawn(async move {
            let path = key.1.clone();
            let step = blocking(move || {
                let remote = device::remote();
                if let (false, Some(known)) = (force, server) {
                    match remote.stat_many(&d, std::slice::from_ref(&path)) {
                        Ok(v) => {
                            if v.into_iter().next().flatten() != Some(known) {
                                return Step::Changed;
                            }
                        }
                        Err(e) => return Step::Failed(e),
                    }
                }
                // Never stopped; written whole or not at all (Remote::upload).
                if let Err(e) = remote.upload(&d, &local, &path, &|_, _| {}, &AtomicBool::new(false)) {
                    return Step::Failed(e);
                }
                Step::Saved(remote.stat_many(&d, &[path]).ok().and_then(|v| v.into_iter().next().flatten()))
            })
            .await
            .unwrap_or_else(|e| Step::Failed(e.to_string()));
            uploaded(w, key, tid, sig, step);
        })
    });
}

fn uploaded(w: Ws, key: Key, tid: u64, sig: Option<Sig>, step: Step) {
    if !alive(&key, tid) {
        return;
    }
    let name = key.0.clone();
    match step {
        Step::Saved(stat) => {
            let at = chrono::Local::now().format("%H:%M").to_string();
            let (stop, clean) = with(&key, |s| {
                s.busy = false;
                s.server = stat;
                s.synced = sig;
                s.saved_at = Some(at.clone());
                (s.stop_after && !s.unsaved(), !s.unsaved())
            })
            .unwrap_or_default();
            row_set(w, &name, tid, |t| {
                t.what = what_of(&base(&key.1), Some(&at));
                t.note.clear();
                t.error = None;
            });
            if clean {
                with(&key, |s| s.pending = false);
                pending_remove(&key);
            }
            // The list shows the new size and time.
            let dir = device::dir_of(&key.1);
            if w.dev.rt_of(&name).dir == dir {
                list(w, &name, &w.dev.rt_of(&name).path);
            }
            if stop {
                stop_session(w, &key);
            }
        }
        Step::Changed => {
            row_set(w, &name, tid, |t| t.note = "Changed on the Device: waiting for your answer".into());
            w.dev.update(&name, |rt| {
                if !rt.edit_asks.iter().any(|a| a.remote == key.1 && a.kind == AskKind::Conflict) {
                    rt.edit_asks.push(EditAsk { remote: key.1.clone(), kind: AskKind::Conflict });
                }
            });
            // The tab must show it to be answered.
            if CLOSING.with(|c| c.borrow().contains(&name)) {
                w.show_page(Page::Device(name.clone()));
            }
        }
        Step::Failed(e) => {
            let note = format!("Upload failed: {e}. Your edit is kept.");
            with(&key, |s| {
                s.busy = false;
                s.stop_after = false;
            });
            CLOSING.with(|c| c.borrow_mut().remove(&name));
            row_set(w, &name, tid, |t| {
                t.note = note.clone();
                t.error = Some(e);
            });
            w.say(note);
        }
    }
    after_change(w, &name);
}

/// Closes the Device's tab once nothing is left to upload, when it waited for that.
fn after_change(w: Ws, name: &str) {
    if !CLOSING.with(|c| c.borrow().contains(name)) {
        return;
    }
    let waiting = SESSIONS.with(|m| m.borrow().iter().any(|(k, s)| k.0 == name && (s.unsaved() || s.busy)));
    if !waiting {
        CLOSING.with(|c| c.borrow_mut().remove(name));
        w.close_page(&Page::Device(name.to_string()));
    }
}

/// Ends the session: its copy is deleted (never one with changes not
/// uploaded, but for a Discard), its row goes.
fn stop_session(w: Ws, key: &Key) {
    let Some(s) = SESSIONS.with(|m| m.borrow_mut().remove(key)) else { return };
    let _ = std::fs::remove_file(&s.local);
    prune_dirs(&s.local);
    if s.pending {
        pending_remove(key);
    }
    w.dev.update(&key.0, |rt| {
        rt.transfers.retain(|t| t.id != s.tid);
        rt.edit_asks.retain(|a| a.remote != key.1);
    });
}

/// Stop on an Editing row: the session ends and its copy goes; with changes
/// not uploaded, Upload or Discard is asked first.
pub fn stop(w: Ws, name: &str, tid: u64) {
    let Some(key) = key_of(name, tid) else { return };
    let (unsaved, busy) = with(&key, |s| (s.unsaved(), s.busy)).unwrap_or_default();
    if !unsaved && !busy {
        stop_session(w, &key);
        return;
    }
    ask_unsaved(w, &key);
}

fn ask_unsaved(w: Ws, key: &Key) {
    w.dev.update(&key.0, |rt| {
        if !rt.edit_asks.iter().any(|a| a.remote == key.1 && a.kind == AskKind::Unsaved) {
            rt.edit_asks.push(EditAsk { remote: key.1.clone(), kind: AskKind::Unsaved });
        }
    });
}

/// The Device's tab is closing: with changes not uploaded it asks (Upload or
/// Discard) and the tab stays until they are answered. True: it asked, or
/// waits for an upload; the tab does not close now.
pub fn ask_before_close(w: Ws, name: &str) -> bool {
    let open: Vec<(Key, bool)> = SESSIONS.with(|m| m.borrow().iter().filter(|(k, s)| k.0 == name && (s.unsaved() || s.busy)).map(|(k, s)| (k.clone(), s.busy)).collect());
    if open.is_empty() {
        return false;
    }
    CLOSING.with(|c| c.borrow_mut().insert(name.to_string()));
    for (key, busy) in &open {
        if !busy {
            ask_unsaved(w, key);
        }
    }
    w.show_page(Page::Device(name.to_string()));
    true
}

/// The connection of the Device ended (or its tab closed, or the Device was
/// removed): nothing is watched any more. A copy with changes not uploaded
/// stays on disk (and in `pending.tsv`); the others are deleted.
pub fn end_device(w: Ws, name: &str) {
    let keys: Vec<Key> = SESSIONS.with(|m| m.borrow().keys().filter(|k| k.0 == name).cloned().collect());
    CLOSING.with(|c| c.borrow_mut().remove(name));
    if keys.is_empty() {
        return;
    }
    for key in keys {
        let Some(s) = SESSIONS.with(|m| m.borrow_mut().remove(&key)) else { continue };
        if s.unsaved() {
            pending_put(&key, &s.local, s.server);
            w.say(format!("Changes to {} were not uploaded: kept in {}. Edit… it again to upload them.", base(&key.1), crate::picker::tilde(&s.local)));
        } else {
            let _ = std::fs::remove_file(&s.local);
            prune_dirs(&s.local);
            if s.pending {
                pending_remove(&key);
            }
        }
    }
    w.dev.update(name, |rt| {
        rt.transfers.retain(|t| !t.editing);
        rt.edit_asks.clear();
    });
}

/// The answer to the first question of the Device `name` about `remote`.
pub fn answer(w: Ws, name: &str, remote: &str, answer: Answer) {
    let key: Key = (name.to_string(), remote.to_string());
    let kind = if matches!(answer, Answer::Overwrite | Answer::KeepServers | Answer::SaveAs) { AskKind::Conflict } else { AskKind::Unsaved };
    w.dev.update(name, |rt| rt.edit_asks.retain(|a| !(a.remote == remote && a.kind == kind)));
    let Some(tid) = with(&key, |s| s.tid) else { return };
    match answer {
        Answer::Overwrite => upload_now(w, key, tid, true),
        Answer::KeepServers => keep_servers(w, key, tid),
        Answer::SaveAs => save_as(w, key, tid),
        Answer::Upload => {
            let go = with(&key, |s| {
                s.stop_after = true;
                !s.busy && s.unsaved()
            })
            .unwrap_or(false);
            if go {
                with(&key, |s| s.attempted = None);
                upload_now(w, key, tid, false);
            } else if with(&key, |s| !s.unsaved() && !s.busy).unwrap_or(false) {
                stop_session(w, &key);
                after_change(w, name);
            }
        }
        Answer::Discard => {
            stop_session(w, &key);
            after_change(w, name);
        }
        Answer::KeepEditing => {
            with(&key, |s| s.stop_after = false);
            CLOSING.with(|c| c.borrow_mut().remove(name));
        }
    }
}

/// The session's copy is as the Device has it (`server`): the copy as it is now counts as uploaded.
fn resynced(w: Ws, key: &Key, tid: u64, server: Option<FileStat>) {
    if !alive(key, tid) {
        return;
    }
    let stop = with(key, |s| {
        let sig = sig_of(&s.local);
        s.server = server;
        s.synced = sig;
        s.seen = sig;
        s.attempted = sig;
        s.busy = false;
        s.pending = false;
        s.stop_after
    })
    .unwrap_or(false);
    pending_remove(key);
    row_set(w, &key.0, tid, |t| t.note.clear());
    if stop {
        stop_session(w, key);
    }
    after_change(w, &key.0);
}

/// A failure of an answer: the changes stay, the session goes on.
fn answer_failed(w: Ws, key: &Key, tid: u64, what: &str, e: String) {
    with(key, |s| {
        s.busy = false;
        s.stop_after = false;
    });
    CLOSING.with(|c| c.borrow_mut().remove(&key.0));
    let note = format!("{what} failed: {e}. Your edit is kept.");
    row_set(w, &key.0, tid, |t| {
        t.note = note.clone();
        t.error = Some(e);
    });
    w.say(note);
}

/// Keep server's: the Device's file is read over the copy (the editor asks to reload it).
fn keep_servers(w: Ws, key: Key, tid: u64) {
    let Some(d) = w.dev.get(&key.0) else { return };
    let (local, path, name) = (with(&key, |s| s.local.clone()).unwrap_or_default(), key.1.clone(), key.0.clone());
    row_set(w, &name, tid, |t| t.note = "Reading the Device's file…".into());
    w.root.run(|| {
        spawn(async move {
            let (d2, p2) = (d, path.clone());
            let server = blocking(move || device::remote().stat_many(&d2, &[p2]).ok().and_then(|v| v.into_iter().next().flatten())).await.ok().flatten();
            xfer::file(w, &name, false, local, path, move |r| match r {
                Ok(_) => resynced(w, &key, tid, server),
                Err(e) => answer_failed(w, &key, tid, "Reading the Device's file", e),
            });
        })
    });
}

/// Save as: the copy is uploaded as `name (1).ext` beside the file; the
/// Device's file stays as it is and is the one later saves are measured against.
fn save_as(w: Ws, key: Key, tid: u64) {
    let Some(d) = w.dev.get(&key.0) else { return };
    let (local, path, name) = (with(&key, |s| s.local.clone()).unwrap_or_default(), key.1.clone(), key.0.clone());
    row_set(w, &name, tid, |t| t.note = "Saving as a new file…".into());
    w.root.run(|| {
        spawn(async move {
            let (d2, p2) = (d, path.clone());
            let planned = blocking(move || {
                let r = device::remote();
                let dir = device::dir_of(&p2);
                let free = keep_both_name(&base(&p2), |c| r.exists(&d2, &format!("{dir}{c}")).unwrap_or(true));
                let server = r.stat_many(&d2, std::slice::from_ref(&p2)).ok().and_then(|v| v.into_iter().next().flatten());
                (format!("{dir}{free}"), server)
            })
            .await;
            let Ok((target, server)) = planned else {
                answer_failed(w, &key, tid, "Saving as a new file", "the Device could not be asked".into());
                return;
            };
            let (shown, dir, n2) = (base(&target), device::dir_of(&target), name.clone());
            xfer::file(w, &name, true, local, target, move |r| match r {
                Ok(_) => {
                    w.say(format!("Saved as {shown}"));
                    if w.dev.rt_of(&n2).dir == dir {
                        list(w, &n2, &w.dev.rt_of(&n2).path);
                    }
                    resynced(w, &key, tid, server);
                }
                Err(e) => answer_failed(w, &key, tid, "Saving as a new file", e),
            });
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_split_into_words_without_a_shell() {
        assert_eq!(split_command("code"), ["code"]);
        assert_eq!(split_command("  open -a  TextEdit "), ["open", "-a", "TextEdit"]);
        assert_eq!(split_command("\"C:\\Program Files\\Notepad++\\notepad++.exe\" -multiInst"), ["C:\\Program Files\\Notepad++\\notepad++.exe", "-multiInst"]);
        assert_eq!(split_command("sh -c 'a b'"), ["sh", "-c", "a b"]);
        assert!(split_command("   ").is_empty());
    }

    #[test]
    fn the_file_is_the_last_argument() {
        let f = Path::new("/tmp/my dir/config.yaml");
        assert_eq!(editor_command("code", f), Some(("code".to_string(), vec!["/tmp/my dir/config.yaml".to_string()])));
        assert_eq!(editor_command("subl -n", f), Some(("subl".to_string(), vec!["-n".to_string(), "/tmp/my dir/config.yaml".to_string()])));
        assert_eq!(editor_command("", f), None);
    }

    #[test]
    fn the_copy_keeps_the_name_and_the_folders() {
        let p = edit_path("prod-2", "/srv/app/../app/config.yaml");
        assert!(p.ends_with("edit/prod-2/srv/app/app/config.yaml"), "{p:?}");
        assert_ne!(edit_path("prod-2", "/a/app.log"), edit_path("prod-2", "/b/app.log"));
        assert!(edit_path("a:b", "/x?y.txt").ends_with("edit/a_b/x_y.txt"));
    }
}
