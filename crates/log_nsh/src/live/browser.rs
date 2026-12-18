//! Browser Console sources in Live Log Spaces (openspec browser-console,
//! tasks 5.1 and 5.6): the tabs and URL Patterns of a Device Browser read as
//! lines, the way a Remote Command is (`follow_open`): a Live file per source
//! in the Log Space, saved in it as `SourceSpec::BrowserTab` and
//! `SourceSpec::UrlPattern` to be read again when it opens again.
//!
//! - [`follow`] is the Follow of the Device Browser's tab (`FollowRequest`),
//!   [`start_sources`] is the Log Space opened again (`live::reopen`). Both end
//!   in [`open`]. The source is `log_core`'s `BrowserConsoleSource`, made by
//!   `devices::browser::console_source` on the Device's hub: the hub connects
//!   by itself and tries again while the browser is not running, so an opened
//!   Log Space reads its tabs without the user pressing Connect (unlike a
//!   Local Command, which never runs by itself). A tab is found again by its
//!   latest URL, or waits (status "Waiting for a tab").
//! - Its lines are read with the built-in Log Format "Browser Console"
//!   ([`FORMAT_ID`]): it is the file's own Log Format, so a Log Space of one
//!   source reads with it, and one of several takes the first source's when
//!   it has none of its own yet (ADR-0022).
//! - The latest URL of each tab (`BrowserLink`) is kept as the `last_url` of
//!   its saved source now and then ([`sync_last_urls`], from the pump's tick)
//!   and when the Log Space stops ([`sync_space`]).
//!
//! No Remote Cache is kept in the app for a live source yet (a Live file
//! holds its lines in memory), so a source starts with no earlier lines to
//! drop what the browser sends again (`BrowserConsoleSource::with_previous`);
//! what a Log Space held goes with it, as for a Remote Command.

use super::held::{LiveFile, LiveSpace};
use super::{SPACES, closed_live, is_live, keep_sources, limits, lock, read_space, sign_ins, start, tick_space};
use crate::device::browser_url::{host_path, pattern_text};
use crate::device::{Device, Follow, Kind};
use crate::devices::browser::{self as hubs, FollowRequest};
use crate::os_words::shown_device_here;
use crate::saved::SourceSpec;
use crate::state::*;
use log_core::browser_console::FORMAT_ID;
use log_core::live::BrowserFollow;
use std::sync::{Arc, Mutex};

/// One source to start: how it is saved, and the tab ticked (a tab picked
/// from the list: its id lives as long as the browser; None: found by URL).
struct Start {
    spec: SourceSpec,
    target_id: Option<String>,
}

/// What a source was started for: the Log Space and what the app says of it.
struct Opened {
    said: String,
}

/// The Follow of a Device Browser's tab: the picks are read in the Live Log
/// Space `req.into` (one of the Device's), or in a new one named after it.
/// The text of what was done, or why nothing was.
pub fn follow(w: Ws, req: FollowRequest) -> Result<String, String> {
    let FollowRequest { device, picks, into, name } = req;
    let d = browser_device(w, &device)?;
    let starts = picks.into_iter().map(|p| Start { spec: p.spec, target_id: p.target_id }).collect();
    open(w, &d, starts, into, name, true).map(|o| o.said)
}

/// A Live Log Space opened again: each source it kept (`SourceSpec::BrowserTab`,
/// `SourceSpec::UrlPattern`) is started on its Device's browser, which
/// connects on its own. Err: why some could not start.
pub(super) fn start_sources(w: Ws, id: u64, sources: &[SourceSpec]) -> Result<(), String> {
    let mut by_device: Vec<(String, Vec<Start>)> = Vec::new();
    for s in sources {
        let Some(device) = s.device() else { continue };
        let start = Start { spec: s.clone(), target_id: None };
        match by_device.iter_mut().find(|(d, _)| *d == device) {
            Some((_, v)) => v.push(start),
            None => by_device.push((device.to_string(), vec![start])),
        }
    }
    let mut errors = Vec::new();
    for (device, starts) in by_device {
        if let Err(e) = browser_device(w, &device).and_then(|d| open(w, &d, starts, Some(id), None, false)) {
            errors.push(e);
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

/// The saved Device `name`, which must be a Device Browser.
fn browser_device(w: Ws, name: &str) -> Result<Device, String> {
    let d = w.dev.get(name).ok_or_else(|| format!("No Device called {name}"))?;
    if d.kind == Kind::Browser { Ok(d) } else { Err(format!("{name} is not a Device Browser")) }
}

/// What a source of `st` follows, as the source takes it and as the Live
/// file holds it, its name in the Log Space, and (a tab) the `last_url`
/// saved for it now. None: not a Browser Console source.
fn parts(st: &Start) -> Option<(BrowserFollow, Follow, String, Option<String>)> {
    match &st.spec {
        SourceSpec::BrowserTab { url, last_url, .. } => {
            // It finds its tab by the latest URL it saw, else by the one it was followed at.
            let now = if last_url.is_empty() { url } else { last_url };
            let base = Some(host_path(url)).filter(|h| !h.is_empty()).unwrap_or_else(|| "tab".to_string());
            Some((BrowserFollow::Tab { target_id: st.target_id.clone(), url: now.clone() }, Follow::Tab(url.clone()), base, Some(now.clone())))
        }
        SourceSpec::UrlPattern { pattern, .. } => Some((BrowserFollow::UrlPattern(pattern.clone()), Follow::UrlPattern(pattern.clone()), pattern_text(pattern), None)),
        _ => None,
    }
}

/// Starts the sources `starts` of the Device `d` in the Live Log Space
/// `into` (one of its, or a closed one that opens again), or in a new one
/// called `name`, else named after the Device. `keep`: the Log Space saves them, to follow them
/// again when it opens again (not when it is being opened from them).
fn open(w: Ws, d: &Device, starts: Vec<Start>, into: Option<u64>, name: Option<String>, keep: bool) -> Result<Opened, String> {
    let device = d.name.as_str();
    if starts.is_empty() {
        return Err("Nothing to follow".to_string());
    }
    let lim = limits(w);
    let into = into.filter(|id| is_live(w, *id) || closed_live(w, *id));
    // A Live Log Space follows any Device's files and tabs (multi-device-live-space): nothing keeps these tabs out of it.
    let id = into.unwrap_or_else(|| {
        let id = w.next_id.get_untracked();
        w.next_id.set(id + 1);
        id
    });
    let space_name = match into {
        Some(id) => w.name_of(id).unwrap_or_default(),
        None => crate::space::numbered(name.as_deref().filter(|n| !n.trim().is_empty()).unwrap_or(&shown_device_here(device)), &w.names_taken()),
    };
    // The lines are read with the Browser Console Log Format (the library's, as the user may have edited it).
    let lib = crate::formats::library();
    let own = lib.iter().find(|f| f.id == FORMAT_ID).cloned();
    let options = crate::formats::options_of(own.as_ref());
    let mut added = Vec::new();
    let mut followed = Vec::new();
    let mut failed = Vec::new();
    SPACES.with(|s| {
        let mut s = s.borrow_mut();
        // Its own Log Format as kept, when it opens again (ADR-0022).
        let (kept, kept_files) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| (e.format.clone(), e.live_file_formats.clone())).unwrap_or_default());
        // Its Clock Offsets and "Giờ như trong file", as kept.
        let (kept_offsets, kept_raw) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| (e.clock_offsets.clone(), e.raw_time)).unwrap_or_default());
        // Its Row Order, as kept.
        let kept_order = super::kept_row_order(w, id);
        let shared = s.entry(id).or_insert_with(|| {
            let mut ls = LiveSpace::new(space_name.clone(), lim);
            ls.format = kept;
            ls.source_formats = kept_files;
            ls.load_clock(kept_offsets, kept_raw);
            ls.load_order(kept_order);
            ls.set_listed(super::kept_file_order(w, id));
            Arc::new(Mutex::new(ls))
        });
        let mut guard = lock(shared);
        let ls = &mut *guard;
        // The names in use with the Device (as shown) each is on: a name another Device's file has gets `name@Device`.
        let on = shown_device_here(device);
        let mut taken: Vec<(String, String)> = ls.files.iter().map(|x| (x.name.clone(), shown_device_here(&x.device))).collect();
        let mut joining: Vec<LiveFile> = Vec::new();
        for st in starts {
            let Some((follow, what, base, saved)) = parts(&st) else { continue };
            // A URL Pattern followed here already is not followed twice (two tabs at one URL are two sources).
            if matches!(what, Follow::UrlPattern(_)) && (ls.follows(device, &what) || joining.iter().any(|x| x.what == what)) {
                continue;
            }
            match hubs::console_source(d, follow, lim.window) {
                Ok((handle, latest)) => {
                    let name = crate::live_sources::suggest_name(&base, &on, &taken);
                    taken.push((name.clone(), on.clone()));
                    let mut file = LiveFile::new(name.clone(), device.to_string(), what, handle, options.clone(), lim.window).with_own(own.clone());
                    if let Some(saved) = saved {
                        file = file.with_browser(latest, saved);
                    }
                    joining.push(file);
                    added.push(name);
                    if keep {
                        followed.push(st.spec);
                    }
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
        log::warn!("follow browser tabs failed: {} (Device {device}): {}", failed.len(), failed.join(", "));
    }
    if added.is_empty() {
        let why = if failed.is_empty() { "nothing new to follow".to_string() } else { failed.join("; ") };
        return Err(format!("Could not follow: {why}"));
    }
    log::info!("opened Live Log Space {id} \"{space_name}\": following {} browser sources on {device}", added.len());
    // The Log Space keeps how to follow them again.
    keep_sources(w, id, &space_name, followed);
    start(w);
    // The tab shows at once (its lines come with the next pump); not for an agent's Agent Tab (`state::quietly`).
    tick_space(w, id, true);
    if let Some(sp) = w.loaded_space_untracked(id).filter(|_| !crate::state::is_quiet()) {
        w.activate(Some(sp));
        w.list.scroll_to_end(false);
        w.live.at_end.set(true);
        w.live.unseen.set(0);
    }
    let into_text = if into.is_some() { space_name.clone() } else { format!("a new Live Log Space “{space_name}”") };
    let mut said = format!("Following {} of {} in {into_text}", added.join(", "), shown_device_here(device));
    if !failed.is_empty() {
        said.push_str(&format!(". Could not follow {}", failed.join(", ")));
    }
    Ok(Opened { said })
}

// ----- the latest URL of each tab ------------------------------------------------------

/// A tab whose latest URL changed since the Log Space kept it.
struct Moved {
    device: String,
    /// The URL it was followed at: with the Device, it names the saved source.
    url: String,
    /// The `last_url` kept now, and the one to keep.
    from: String,
    to: String,
}

/// Keeps the latest URL of every Browser Console tab the Live Log Spaces
/// read, as the `last_url` of its saved source (called now and then by the
/// pump's tick: a tab that moves often is not saved at every move).
pub(super) fn sync_last_urls(w: Ws) {
    let ids: Vec<u64> = SPACES.with(|s| s.borrow().keys().copied().collect());
    for id in ids {
        sync_space(w, id);
    }
}

/// [`sync_last_urls`] for the Live Log Space `id`: it finds each tab again
/// by this URL when it opens again, or after the browser started again.
pub(super) fn sync_space(w: Ws, id: u64) {
    let moved: Vec<Moved> = read_space(id, |ls| {
        ls.files
            .iter()
            .filter_map(|f| {
                let (Follow::Tab(url), Some(link)) = (&f.what, &f.browser) else { return None };
                let now = link.latest.get();
                (!now.is_empty() && now != link.saved).then(|| Moved { device: f.device.clone(), url: url.clone(), from: link.saved.clone(), to: now })
            })
            .collect()
    })
    .unwrap_or_default();
    if moved.is_empty() {
        return;
    }
    w.spaces.update(|v| {
        let Some(e) = v.iter_mut().find(|e| e.id == id) else { return };
        for m in &moved {
            let at = e.sources.iter().position(|s| matches!(s, SourceSpec::BrowserTab { device, url, .. } if *device == m.device && *url == m.url && s.latest_url() == Some(m.from.as_str())));
            if let Some(SourceSpec::BrowserTab { last_url, .. }) = at.and_then(|i| e.sources.get_mut(i)) {
                *last_url = m.to.clone();
            }
        }
    });
    // Kept (or the source is not saved any more): not tried again until it moves again.
    sign_ins(id, |ls| {
        for f in ls.files.iter_mut() {
            let Follow::Tab(url) = &f.what else { continue };
            let Some(link) = f.browser.as_mut() else { continue };
            if let Some(m) = moved.iter().find(|m| m.device == f.device && m.url == *url && m.from == link.saved) {
                link.saved = m.to.clone();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(url: &str, last_url: &str, id: Option<&str>) -> Start {
        Start { spec: SourceSpec::BrowserTab { device: "chrome-dev".into(), url: url.into(), last_url: last_url.into() }, target_id: id.map(str::to_string) }
    }

    #[test]
    fn a_tab_is_followed_by_its_id_now_and_by_its_latest_url_after() {
        let (follow, what, name, saved) = parts(&tab("http://localhost:3000/cart", "http://localhost:3000/cart/7", Some("A"))).unwrap();
        assert_eq!(follow, BrowserFollow::Tab { target_id: Some("A".into()), url: "http://localhost:3000/cart/7".into() });
        // The Live file is named by the URL it was followed at, the source finds the tab by the latest.
        assert_eq!(what, Follow::Tab("http://localhost:3000/cart".into()));
        assert_eq!(name, "localhost:3000/cart");
        assert_eq!(saved.as_deref(), Some("http://localhost:3000/cart/7"));
        // Saved before the latest URL was kept: the one it was followed at.
        let (follow, _, _, saved) = parts(&tab("http://localhost:3000/cart", "", None)).unwrap();
        assert_eq!(follow, BrowserFollow::Tab { target_id: None, url: "http://localhost:3000/cart".into() });
        assert_eq!(saved.as_deref(), Some("http://localhost:3000/cart"));
        // A tab with no URL yet still has a name.
        assert_eq!(parts(&tab("", "", None)).unwrap().2, "tab");
    }

    #[test]
    fn a_url_pattern_is_followed_by_its_pattern_and_has_no_latest_url() {
        let st = Start { spec: SourceSpec::UrlPattern { device: "chrome-dev".into(), pattern: "localhost:3000/*".into() }, target_id: None };
        let (follow, what, name, saved) = parts(&st).unwrap();
        assert_eq!(follow, BrowserFollow::UrlPattern("localhost:3000/*".into()));
        assert_eq!(what, Follow::UrlPattern("localhost:3000/*".into()));
        assert_eq!(name, "localhost:3000/*");
        assert_eq!(saved, None);
    }

    #[test]
    fn what_is_not_a_browser_source_is_left_out() {
        let st = Start { spec: SourceSpec::RemoteCommand { device: "d".into(), command: "x".into() }, target_id: None };
        assert!(parts(&st).is_none());
    }
}
