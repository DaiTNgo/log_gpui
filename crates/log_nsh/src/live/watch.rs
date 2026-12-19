//! Which Log Spaces read now (rule 44, "Only The Open Tab Reads", and its
//! exceptions), Watch, and the new ERRORs a tab has not seen.
//!
//! [`reads_now`] is the one place that decides whether a Log Space reads,
//! and why ([`Reason`]): the Live pump (`live::tick`) pumps and builds only
//! those, Pauses the sources of the others and Resumes them when they read
//! again; the Warm Tab Budget (`crate::warm`) never lets go of one. A new
//! reason is one more [`Reason`] and one more test in [`reads_now`].
//!
//! Watch is a switch per tab of a Live Log Space (`TabRef::watch`), on from
//! the tab's menu or the status bar, at most [`WATCH_MAX`] at once: the tab
//! reads on while another shows. A Live Log Space with a Remote Command
//! reads on the same way without it (live-tab-watch, decision 7): it is not
//! counted in the limit and has no switch. An Agent Tab reads on its own
//! only while an MCP call runs on it ([`Reason::Call`], `live::call`), or
//! on Watch (an agent turns it on with `open_tab`'s `watch` or the Command
//! `live.watch`). Each Live file counts the new
//! lines whose LEVEL is ERROR or above (`held::LiveFile::errors`); a tab's
//! [`new_errors`] are those since it last showed.

use crate::saved::{SourceSpec, SpaceKind, TabRef};
use crate::state::*;
use nsh_core::prelude::*;
use std::collections::HashMap;

/// The most tabs on Watch at once (live-tab-watch, decision 4).
pub const WATCH_MAX: usize = 3;

/// What the status bar says when a fourth tab is put on Watch.
pub const WATCH_FULL: &str = "Already 3 tabs on Watch — turn Watch off on one of them first";

/// Why a Log Space reads now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    /// The tab shown is one of its tabs (the user's or an Agent Tab).
    Shown,
    /// One of its tabs is on Watch.
    Watch,
    /// It follows a Remote Command or a Browser Console tab: they have no
    /// file to read again, so it reads while any of its tabs is open
    /// (decision 7; browser-console decision 6).
    Command,
    /// A command runs in its Log Terminal (a Terminal Log Space): it reads
    /// while any of its tabs is open (terminal-log-space, ADR-0039). The
    /// sign says so; reading itself is as for [`Reason::Command`].
    Terminal,
    /// One of its Agent Tabs is being called: an MCP call has it as its
    /// target and runs now (decision 6). Between calls an Agent Tab reads
    /// nothing of its own, as the user's tab left (`live::call`).
    Call,
}

/// Why the Log Space `id` reads now, if it does (None: it reads nothing,
/// and stays a Warm Tab or goes Dormant). Not tracked.
pub fn reads_now(w: Ws, id: u64) -> Option<Reason> {
    if w.view_key().is_some_and(|(s, _)| s == id) {
        return Some(Reason::Shown);
    }
    let (watched, called, tabbed) = w.tabs.with_untracked(|v| {
        let of: Vec<&TabRef> = v.iter().filter(|t| t.space == id).collect();
        let called = w.groups.called.with_untracked(|c| of.iter().any(|t| !t.is_user() && c.contains(&t.view)));
        (of.iter().any(|t| t.watch), called, !of.is_empty())
    });
    if !tabbed {
        return None;
    }
    if watched && is_live_kind(w, id) {
        return Some(Reason::Watch);
    }
    if has_command(w, id) {
        return Some(Reason::Command);
    }
    if called {
        return Some(Reason::Call);
    }
    None
}

/// Whether the Live Log Space `id` reads while none of its tabs shows: a
/// tab of it is on Watch, or it follows a Remote Command.
#[allow(dead_code)] // for live-tab-watch groups 2 and 4
pub fn reads_hidden(w: Ws, id: u64) -> bool {
    is_watched(w, id) || has_command(w, id)
}

/// Whether a tab of the Live Log Space `id` is on Watch.
#[allow(dead_code)] // for live-tab-watch groups 2, 4 and 5
pub fn is_watched(w: Ws, id: u64) -> bool {
    w.tabs.with_untracked(|v| v.iter().any(|t| t.space == id && t.watch)) && is_live_kind(w, id)
}

/// Why tab `t` reads while it does not show: [`Reason::Watch`] (its
/// switch is on) or [`Reason::Command`] (its Log Space follows a Remote
/// Command); None otherwise. What the tab's Watch sign says (group 4).
pub fn watch_of(w: Ws, t: &TabRef) -> Option<Reason> {
    if !is_live_kind(w, t.space) {
        return None;
    }
    if has_command(w, t.space) {
        return Some(if super::terminal::is_terminal_space(w, t.space) { Reason::Terminal } else { Reason::Command });
    }
    t.watch.then_some(Reason::Watch)
}

/// Whether the Log Space `id` is a Live Log Space (read now or not).
fn is_live_kind(w: Ws, id: u64) -> bool {
    w.spaces.with_untracked(|v| v.iter().any(|e| e.id == id && e.kind == SpaceKind::Live))
}

/// Whether the Live Log Space `id` follows a source with no file to read
/// again, a Remote Command or a Browser Console tab or URL Pattern (as read
/// now, else as kept): it reads while any of its tabs is open (ADR-0026).
pub fn has_command(w: Ws, id: u64) -> bool {
    if let Some(yes) = w.live.info.with_untracked(|m| m.get(&id).map(|i| i.files.iter().any(reads_while_open))) {
        if yes {
            return true;
        }
    }
    w.spaces.with_untracked(|v| v.iter().any(|e| e.id == id && e.sources.iter().any(SourceSpec::reads_while_open)))
}

/// Whether the file `f` reads while a tab of its Log Space is open: it has no
/// file to read again (a Remote Command, a Logcat, a Browser Console), or it
/// is a Log Terminal with a command running (an idle shell follows rule 44).
fn reads_while_open(f: &super::FileInfo) -> bool {
    match f.what {
        crate::device::Follow::Terminal => f.terminal.as_ref().is_some_and(|t| t.phase == log_core::terminal::Phase::Running),
        ref other => other.is_stream(),
    }
}

/// Whether tab `t` may be put on Watch: a tab of a Live Log Space that
/// follows no Remote Command (that one reads anyway).
pub fn can_watch(w: Ws, t: &TabRef) -> bool {
    is_live_kind(w, t.space) && !has_command(w, t.space)
}

/// The tabs on Watch now (their places in `Ws::tabs`): those counted in
/// [`WATCH_MAX`].
pub fn watching(w: Ws) -> Vec<usize> {
    w.tabs.with_untracked(|v| v.iter().enumerate().filter(|(_, t)| t.watch).map(|(i, _)| i).collect())
}

/// Tab `t` by name, as a note or an agent reads it: its Log Space's name
/// (with its file's, for a File View); an Agent Tab's with its id and its
/// group's name.
pub fn tab_name(w: Ws, t: &TabRef) -> String {
    let (name, file) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == t.space).map(|e| (e.name.clone(), t.part.and_then(|i| e.names.get(i).cloned())))).unwrap_or_default();
    let base = match file {
        Some(f) => format!("{name} › {f}"),
        None => name,
    };
    if t.is_user() {
        return base;
    }
    let group = t.group.and_then(|g| w.group(g)).map(|g| g.name).unwrap_or_default();
    format!("{base} (Agent Tab {} of {group})", t.view.0)
}

/// What a Watch refused for the limit says to an agent: [`WATCH_FULL`] and
/// the tabs on Watch now, by name.
pub fn watch_full(w: Ws) -> String {
    let tabs: Vec<TabRef> = w.tabs.with_untracked(|v| v.iter().filter(|t| t.watch).copied().collect());
    let names: Vec<String> = tabs.iter().map(|t| tab_name(w, t)).collect();
    format!("{WATCH_FULL}. On Watch now: {}", names.join("; "))
}

/// What the status bar says once tab `name` is put on Watch, or off it.
pub fn watch_said(name: &str, on: bool) -> String {
    if on { format!("Watching {name} — it reads on while you look at another tab") } else { format!("{name} no longer on Watch — it stops reading when you leave it") }
}

/// Puts tab `i` on Watch (`on`) or off it. Err: it cannot have Watch, or
/// [`WATCH_MAX`] tabs are on Watch already (it stays off). A Log Space no
/// tab reads yet (Dormant) is read at once, without showing.
pub fn set_watch(w: Ws, i: usize, on: bool) -> Result<(), String> {
    let Some(t) = w.tabs.with_untracked(|v| v.get(i).copied()) else { return Err("no such tab".into()) };
    if t.watch == on {
        return Ok(());
    }
    if on {
        if !can_watch(w, &t) {
            return Err(if is_live_kind(w, t.space) { "a Live Log Space with a Remote Command or a Browser Console tab reads while its tab is open: it has no Watch".into() } else { "only a tab of a Live Log Space has Watch".into() });
        }
        if watching(w).len() >= WATCH_MAX {
            return Err(WATCH_FULL.into());
        }
    }
    w.tabs.update(|v| {
        if let Some(t) = v.get_mut(i) {
            t.watch = on;
        }
    });
    crate::activity::record("live-watch", if on { "on" } else { "off" }.to_string());
    log::info!("Watch {} on tab of Log Space {}", if on { "on" } else { "off" }, t.space);
    if on && w.loaded_space_untracked(t.space).is_none() && !super::is_live(w, t.space) {
        crate::state::quietly(|| super::reopen(w, t.space));
    }
    // It reads now, or no longer: at once, not at the next tick.
    super::settle_reads(w);
    Ok(())
}

/// Watch on or off for tab `i`, from its menu or the status bar: what
/// stops it is said in the status bar.
pub fn toggle_watch(w: Ws, i: usize) {
    let Some(t) = w.tabs.with_untracked(|v| v.get(i).copied()) else { return };
    let name = w.name_of(t.space).unwrap_or_default();
    match set_watch(w, i, !t.watch) {
        Ok(()) => w.say(watch_said(&name, !t.watch)),
        Err(e) => w.say(e),
    }
}

/// [`toggle_watch`] on the tab shown (the status bar's button).
pub fn toggle_watch_shown(w: Ws) {
    if let Some(i) = w.shown_tab() {
        toggle_watch(w, i);
    }
}

/// Whether the tab shown is on Watch. Tracked (the status bar's button).
pub fn shown_watched(w: Ws) -> bool {
    match w.shown_tab_tracked() {
        Some(i) => w.tabs.with(|v| v.get(i).is_some_and(|t| t.watch)),
        None => false,
    }
}

/// A tab, by its Log Space, its file and its View (one of a kind).
type TabKey = (u64, Option<usize>, ViewId);

fn key_of(t: &TabRef) -> TabKey {
    (t.space, t.part, t.view)
}

/// The tab shown now, by key. Tracked.
fn shown_key(w: Ws) -> Option<TabKey> {
    let i = w.shown_tab_tracked()?;
    w.tabs.with_untracked(|v| v.get(i).map(key_of))
}

/// Every new ERROR line the Log Space `space` (or its file `part`) took in
/// since it was followed. Tracked on what the Live Log Spaces show.
fn errors_total(w: Ws, space: u64, part: Option<usize>) -> u64 {
    w.live.info.with(|m| {
        m.get(&space).map_or(0, |i| match part {
            None => i.files.iter().map(|f| f.errors).sum(),
            Some(p) => i.files.get(p).map_or(0, |f| f.errors),
        })
    })
}

/// The lines whose LEVEL is ERROR or above that came into tab `t`'s Log
/// Space (its file, for a File View) since it last showed: 0 while it
/// shows. Whatever its Filter; lines held while Paused count once Resumed
/// (they come into the view then). Tracked.
pub fn new_errors(w: Ws, t: &TabRef) -> u64 {
    let key = key_of(t);
    if shown_key(w) == Some(key) {
        return 0;
    }
    let total = errors_total(w, t.space, t.part);
    let seen = w.live.seen.with(|s| s.get(&key).copied().unwrap_or(0));
    total.saturating_sub(seen)
}

/// Keeps, for the tab left and the tab shown, how many ERROR lines they
/// had then: [`new_errors`] counts from there. Tabs gone are forgotten.
/// Called when the tab shown changes.
fn note_shown(w: Ws, before: Option<TabKey>, now: Option<TabKey>) {
    let tabs: Vec<TabKey> = w.tabs.with_untracked(|v| v.iter().map(key_of).collect());
    let mut seen: HashMap<TabKey, u64> = w.live.seen.get_untracked();
    seen.retain(|k, _| tabs.contains(k));
    for k in [before, now].into_iter().flatten() {
        if tabs.contains(&k) {
            seen.insert(k, untracked(|| errors_total(w, k.0, k.1)));
        }
    }
    if w.live.seen.with_untracked(|s| *s != seen) {
        w.live.seen.set(seen);
    }
}

/// Forgets what the tabs of the Log Space `id` had seen (it stopped reading:
/// its counts start again).
pub(super) fn forget(w: Ws, id: u64) {
    if w.live.seen.with_untracked(|s| s.keys().any(|k| k.0 == id)) {
        w.live.seen.update(|s| s.retain(|k, _| k.0 != id));
    }
}

/// Called once: when the tab shown changes, what it and the tab left had
/// seen is kept, and the Log Spaces read (or stop reading) at once.
pub(super) fn install(w: Ws) {
    let last: std::rc::Rc<std::cell::Cell<Option<TabKey>>> = Default::default();
    effect(move || {
        let now = shown_key(w);
        untracked(|| {
            let before = last.replace(now);
            if before != now {
                note_shown(w, before, now);
                super::settle_reads(w);
            }
        });
    });
}
