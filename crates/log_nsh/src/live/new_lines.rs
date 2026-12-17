//! The New Lines Sign (live-tab-watch group 2): a tab of a Live Log Space
//! that is open but reads nothing now (rule 44: not shown, not on Watch,
//! no Remote Command, no Agent Tab reading it) shows that its files have
//! new lines, learned from their sizes alone, never by reading a line.
//!
//! When such a Log Space is left ([`left`]), the size and the time of the
//! last change of each of its files are noted. Every [`CHECK`], for each
//! Log Space with a tab open that reads nothing, they are asked again, off
//! the UI thread: one batch per Device for its Remote Files
//! (`device::Remote::stat_many`), the disk for Local Live Files, and the
//! folder of each Live Glob listed in the same round (a new file that
//! matches counts). A file whose size differs from then, or that changed
//! later, or that is new, gives its Log Space the sign: so a rotated or
//! truncated file counts too, not only one that grew (the design's open
//! question, as it proposes). A file gone counts for nothing; a Device
//! that cannot be asked leaves the sign as it was.
//!
//! The sign goes when the Log Space reads again (its tab is shown, put on
//! Watch, …: [`seen`]); closed tabs are never checked. What the tab bar
//! draws is [`has_new_lines`].

use super::watch::reads_now;
use crate::device::{self, Device, FileEntry, FileStat, Follow};
use crate::os_words::LOCAL_DEVICE;
use crate::saved::{SourceSpec, SpaceKind};
use crate::state::*;
use nsh_core::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// How often the files of the Live Log Spaces that read nothing are looked at.
pub const CHECK: Duration = Duration::from_secs(5);

/// A file, by its Device and its path there.
type Key = (String, String);

/// What a Log Space's files are at one time: those there, by Device and path.
type Snapshot = HashMap<Key, FileStat>;

/// A Live Glob of a Log Space, as kept in its sources.
#[derive(Clone)]
struct GlobAt {
    device: String,
    /// Ends with `/`.
    dir: String,
    pattern: String,
    /// It adds no new files: a new one that matches does not count.
    stopped: bool,
}

/// What one round looks at for one Log Space.
#[derive(Clone)]
struct Plan {
    id: u64,
    /// The [`Left`] it was planned for: a round that comes back after the
    /// Log Space was shown and left again is not taken.
    epoch: u64,
    files: Vec<Key>,
    globs: Vec<GlobAt>,
}

/// A Log Space left: what its files were then (None until the first round
/// after it was left has come back).
struct Left {
    epoch: u64,
    base: Option<Snapshot>,
}

/// What one round found on one Device: each file asked, each Live Glob's
/// folder listed (None: it could not be listed).
#[derive(Default)]
struct Found {
    files: HashMap<String, Option<FileStat>>,
    dirs: HashMap<String, Option<Vec<FileEntry>>>,
}

thread_local! {
    /// The Live Log Spaces left, by id (the UI thread keeps them).
    static LEFT: RefCell<HashMap<u64, Left>> = RefCell::new(HashMap::new());
    static EPOCH: Cell<u64> = const { Cell::new(0) };
    /// A round is out: the next waits for it.
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    /// A Log Space was left while a round was out: another round at once after it.
    static AGAIN: Cell<bool> = const { Cell::new(false) };
}

fn next_epoch() -> u64 {
    EPOCH.with(|e| {
        e.set(e.get() + 1);
        e.get()
    })
}

/// Whether the Live Log Space `id` has the New Lines Sign. Tracked.
pub fn has_new_lines(w: Ws, id: u64) -> bool {
    w.live.new_lines.with(|s| s.contains(&id))
}

/// The Live Log Space `id` stopped reading (its tab was left): what its
/// files are now is noted at once, off the UI thread; from then on, files
/// that change give it the sign.
pub(super) fn left(w: Ws, id: u64) {
    let epoch = next_epoch();
    LEFT.with(|l| l.borrow_mut().insert(id, Left { epoch, base: None }));
    check(w);
}

/// The Live Log Space `id` reads (or was closed): its sign goes, and what
/// was noted when it was left. Cheap when there is nothing to forget.
pub(super) fn seen(w: Ws, id: u64) {
    LEFT.with(|l| l.borrow_mut().remove(&id));
    if w.live.new_lines.with_untracked(|s| s.contains(&id)) {
        w.live.new_lines.update(|s| {
            s.remove(&id);
        });
    }
}

/// Called once: a round every [`CHECK`].
pub(super) fn install(w: Ws) {
    w.root.run(|| {
        set_interval(CHECK, move || check(w));
    });
}

/// Whether the Log Space `id` is a Live Log Space.
fn is_live_kind(w: Ws, id: u64) -> bool {
    w.spaces.with_untracked(|v| v.iter().any(|e| e.id == id && e.kind == SpaceKind::Live))
}

/// The Live Log Spaces with a tab open that read nothing now.
fn left_now(w: Ws) -> Vec<u64> {
    let mut open: Vec<u64> = w.tabs.with_untracked(|v| v.iter().map(|t| t.space).collect());
    open.sort_unstable();
    open.dedup();
    open.into_iter().filter(|id| is_live_kind(w, *id) && reads_now(w, *id).is_none()).collect()
}

/// What a round asks for the Log Space `id`: the files it reads now (a
/// Warm Tab's, those its Live Globs brought too) and those it keeps in its
/// sources (a Dormant Tab's), and its Live Globs.
fn plan_of(w: Ws, id: u64, epoch: u64) -> Plan {
    let mut files: Vec<Key> = w.live.info.with_untracked(|m| {
        m.get(&id)
            .map(|i| i.files.iter().filter_map(|f| if let Follow::File(p) = &f.what { Some((f.device.clone(), p.clone())) } else { None }).collect())
            .unwrap_or_default()
    });
    let mut globs = Vec::new();
    let sources = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| e.sources.clone()).unwrap_or_default());
    for s in sources {
        match s {
            SourceSpec::RemoteFile { device, path, .. } => files.push((device, path)),
            SourceSpec::LiveGlob { device, dir, pattern, stopped, .. } => globs.push(GlobAt { device, dir, pattern, stopped }),
            _ => {}
        }
    }
    files.sort();
    files.dedup();
    Plan { id, epoch, files, globs }
}

/// A round: the Log Spaces left are planned (those that read again or were
/// closed are forgotten, one never left in this run, such as a Dormant Tab
/// since the start, is noted as left now), their files are asked off the
/// UI thread, and what came back is weighed on it ([`take_in`]).
fn check(w: Ws) {
    let now = left_now(w);
    // Forget what reads again or was closed.
    let gone: Vec<u64> = LEFT.with(|l| l.borrow().keys().copied().filter(|id| !now.contains(id)).collect());
    for id in gone {
        seen(w, id);
    }
    let stale: Vec<u64> = w.live.new_lines.with_untracked(|s| s.iter().copied().filter(|id| !now.contains(id)).collect());
    for id in stale {
        seen(w, id);
    }
    if now.is_empty() {
        return;
    }
    if RUNNING.with(Cell::get) {
        AGAIN.with(|a| a.set(true));
        return;
    }
    let plans: Vec<Plan> = now
        .into_iter()
        .map(|id| {
            let epoch = LEFT.with(|l| {
                let mut l = l.borrow_mut();
                l.entry(id).or_insert_with(|| Left { epoch: next_epoch(), base: None }).epoch
            });
            plan_of(w, id, epoch)
        })
        .filter(|p| !p.files.is_empty() || !p.globs.is_empty())
        .collect();
    if plans.is_empty() {
        return;
    }
    // One batch per Device: its files, and its Live Globs' folders.
    let mut asks: Vec<(String, Option<Device>, Vec<String>, Vec<String>)> = Vec::new();
    for p in &plans {
        let wanted = p.files.iter().map(|(d, f)| (d.clone(), Some(f.clone()), None)).chain(p.globs.iter().map(|g| (g.device.clone(), None, Some(g.dir.clone()))));
        for (device, file, dir) in wanted {
            let at = match asks.iter().position(|a| a.0 == device) {
                Some(i) => i,
                None => {
                    let d = if device == LOCAL_DEVICE { None } else { w.dev.get(&device) };
                    asks.push((device, d, Vec::new(), Vec::new()));
                    asks.len() - 1
                }
            };
            let a = &mut asks[at];
            if let Some(f) = file.filter(|f| !a.2.contains(f)) {
                a.2.push(f);
            }
            if let Some(d) = dir.filter(|d| !a.3.contains(d)) {
                a.3.push(d);
            }
        }
    }
    RUNNING.with(|r| r.set(true));
    w.root.run(|| {
        spawn(async move {
            // Not out any more, whatever happens to the task.
            struct Done;
            impl Drop for Done {
                fn drop(&mut self) {
                    let _ = RUNNING.try_with(|r| r.set(false));
                }
            }
            let done = Done;
            let found = blocking(move || look(asks)).await;
            drop(done);
            if let Ok(found) = found {
                take_in(w, plans, found);
            }
            if AGAIN.with(|a| a.replace(false)) {
                check(w);
            }
        })
    });
}

/// On a worker thread: what each Device says of its files and folders. A
/// Device that cannot be asked (not saved any more, not reached) is left
/// out: its Log Spaces keep their sign as it was this round.
fn look(asks: Vec<(String, Option<Device>, Vec<String>, Vec<String>)>) -> HashMap<String, Found> {
    let mut out = HashMap::new();
    for (name, d, files, dirs) in asks {
        let found = if name == LOCAL_DEVICE {
            Some(look_here(&files, &dirs))
        } else {
            d.and_then(|d| look_on(&d, &files, &dirs))
        };
        if let Some(f) = found {
            out.insert(name, f);
        }
    }
    out
}

/// The files and folders of a Device, through the connection it has.
fn look_on(d: &Device, files: &[String], dirs: &[String]) -> Option<Found> {
    let remote = device::remote();
    let mut found = Found::default();
    if !files.is_empty() {
        match remote.stat_many(d, files) {
            Ok(v) if v.len() == files.len() => found.files = files.iter().cloned().zip(v).collect(),
            Ok(_) => return None,
            Err(e) => {
                log::debug!("new lines: asking {} files failed (Device {}): {e}", files.len(), d.name);
                return None;
            }
        }
    }
    for dir in dirs {
        found.dirs.insert(dir.clone(), remote.list(d, dir).ok());
    }
    Some(found)
}

/// The files and folders of this computer, from the disk.
fn look_here(files: &[String], dirs: &[String]) -> Found {
    let secs = |m: &std::fs::Metadata| m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|t| t.as_secs());
    let mut found = Found::default();
    for f in files {
        found.files.insert(f.clone(), std::fs::metadata(f).ok().map(|m| (m.len(), secs(&m))));
    }
    for dir in dirs {
        let listed = std::fs::read_dir(dir).ok().map(|rd| {
            rd.filter_map(Result::ok)
                .filter_map(|e| {
                    let m = e.metadata().ok()?;
                    Some(FileEntry { name: e.file_name().to_string_lossy().into_owned(), is_dir: m.is_dir(), size: m.len(), modified: secs(&m), ..Default::default() })
                })
                .collect()
        });
        found.dirs.insert(dir.clone(), listed);
    }
    found
}

/// What the files of `p` are now, from what a round found, and which of
/// them would not count if new (a stopped Live Glob's). None: a Device or
/// a folder could not be asked.
fn snapshot(p: &Plan, found: &HashMap<String, Found>) -> Option<(Snapshot, HashSet<Key>)> {
    let mut now = Snapshot::new();
    let mut not_new = HashSet::new();
    for (device, path) in &p.files {
        if let Some(st) = found.get(device)?.files.get(path)? {
            now.insert((device.clone(), path.clone()), *st);
        }
    }
    for g in &p.globs {
        let entries = found.get(&g.device)?.dirs.get(&g.dir)?.as_ref()?;
        let pat = format!("{}{}", g.dir, g.pattern);
        for name in device::glob_picks(&pat, entries) {
            let Some(e) = entries.iter().find(|e| e.name == name) else { continue };
            let key = (g.device.clone(), format!("{}{name}", g.dir));
            if g.stopped {
                not_new.insert(key.clone());
            }
            now.entry(key).or_insert((e.size, e.modified));
        }
    }
    Some((now, not_new))
}

/// Whether the files `now` have new lines since `base`: one is new (and
/// counts as new), one's size differs, or one changed later.
fn has_news(base: &Snapshot, now: &Snapshot, not_new: &HashSet<Key>) -> bool {
    now.iter().any(|(k, (size, at))| match base.get(k) {
        None => !not_new.contains(k),
        Some((was, then)) => size != was || matches!((at, then), (Some(a), Some(t)) if a > t),
    })
}

/// On the UI thread: what a round found. The first round after a Log Space
/// was left notes its files; the next ones give it the sign when they
/// differ. A Log Space shown, closed or left again meanwhile is passed over.
fn take_in(w: Ws, plans: Vec<Plan>, found: HashMap<String, Found>) {
    let mut signed = Vec::new();
    for p in plans {
        let Some((now, not_new)) = snapshot(&p, &found) else { continue };
        let news = LEFT.with(|l| {
            let mut l = l.borrow_mut();
            let Some(left) = l.get_mut(&p.id).filter(|x| x.epoch == p.epoch) else { return false };
            if left.base.is_none() {
                left.base = Some(now);
                return false;
            }
            left.base.as_ref().is_some_and(|base| has_news(base, &now, &not_new))
        });
        if news && reads_now(w, p.id).is_none() {
            signed.push(p.id);
        }
    }
    signed.retain(|id| !w.live.new_lines.with_untracked(|s| s.contains(id)));
    if signed.is_empty() {
        return;
    }
    log::info!("New Lines Sign on {} Live Log Spaces left", signed.len());
    w.live.new_lines.update(|s| s.extend(signed));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(p: &str) -> Key {
        ("prod-2".to_string(), p.to_string())
    }

    #[test]
    fn a_file_that_grew_shrank_or_changed_has_news() {
        let base: Snapshot = [(k("/a"), (100, Some(10))), (k("/b"), (50, Some(10)))].into_iter().collect();
        let none = HashSet::new();
        assert!(!has_news(&base, &base, &none), "nothing changed");
        let grew: Snapshot = [(k("/a"), (120, Some(11))), (k("/b"), (50, Some(10)))].into_iter().collect();
        assert!(has_news(&base, &grew, &none));
        // Rotated: shorter than when left.
        let rotated: Snapshot = [(k("/a"), (20, Some(12))), (k("/b"), (50, Some(10)))].into_iter().collect();
        assert!(has_news(&base, &rotated, &none));
        // Written over with as many bytes: only its time says so.
        let rewritten: Snapshot = [(k("/a"), (100, Some(13))), (k("/b"), (50, Some(10)))].into_iter().collect();
        assert!(has_news(&base, &rewritten, &none));
        // Gone: nothing to read.
        let gone: Snapshot = [(k("/b"), (50, Some(10)))].into_iter().collect();
        assert!(!has_news(&base, &gone, &none));
        // New (a Live Glob's new match), unless its glob is stopped.
        let more: Snapshot = [(k("/a"), (100, Some(10))), (k("/b"), (50, Some(10))), (k("/c"), (1, Some(14)))].into_iter().collect();
        assert!(has_news(&base, &more, &none));
        let stopped: HashSet<Key> = [k("/c")].into_iter().collect();
        assert!(!has_news(&base, &more, &stopped));
    }
}
