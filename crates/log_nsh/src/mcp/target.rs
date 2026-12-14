//! What an MCP call acts on and who makes it (openspec `agent-group-mcp`,
//! design decision 6, ADR-0025; tasks 7.4, 8.4, 8.5).
//!
//! A call that changes something names its `target`: the id of an Agent Tab
//! (as `open_tab` and `list_tabs` give it), or `user` for the tab the user
//! is looking at. With an Agent Tab it also sends `group`, the code
//! `open_group` gave: the code is what lets a client act on its group, and a
//! tab of another group is refused. The server keeps no MCP session: the
//! code works across connections until the group is closed.
//!
//! [`enter`] starts a call of a group: the group's chip shows its busy mark
//! until the call ends ([`Busy`] dropped), and the group's name goes into
//! the app's log line of the call ([`Who`]).
//!
//! The Agent Tab a call runs on is "being called" until it ends ([`Calls`],
//! `live::call`, live-tab-watch decision 6): its Log Space reads while the
//! call runs, and only then unless it shows or is on Watch. One that read
//! nothing (a Warm or Dormant Tab) catches up first: [`enter`] answers once
//! it has (a Dormant one is read again), so the call then runs on every
//! line written meanwhile.

use crate::agent_group::DEFAULT_NAME;
use crate::cmd_ctx::acting;
use crate::mcp::bridge::WsHandle;
use crate::mcp::gate::{Level, gate};
use crate::saved::SpaceKind;
use crate::state::{GroupId, ViewId, Ws};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// `target`'s word for the tab the user is looking at.
pub const USER: &str = "user";

/// Why a call that changes something without `target` runs nothing.
pub const NEED_TARGET: &str = "`target` is needed: the id of one of your Agent Tabs (from open_tab or list_tabs), or \"user\" for the tab the user is looking at (only when the user asked you to act on what they see)";

/// Why a change on an Agent Tab without its group's code runs nothing.
pub const NEED_GROUP: &str = "`group` is needed with an Agent Tab as `target`: the code open_group gave";

/// What a call acts on, worked out on the UI thread ([`resolve`]).
#[derive(Clone, Debug, PartialEq)]
pub struct On {
    /// The View: an Agent Tab's, or the one the window shows (`user`).
    pub view: ViewId,
    /// The Agent Tab's group, or with `user` the group the call named.
    pub group: Option<GroupId>,
    /// `user` was the target: the tab the user is looking at.
    pub user: bool,
    /// The agent's name, as the status bar says it: its group's, else "Agent".
    pub actor: String,
}

/// An Agent Tab's id as the tools write it: its View's number.
pub fn tab_id(v: ViewId) -> String {
    v.0.to_string()
}

/// An Agent Tab's id as sent (`7`, also `tab-7`).
pub fn parse_tab(s: &str) -> Option<ViewId> {
    let s = s.trim();
    s.strip_prefix("tab-").unwrap_or(s).parse::<u32>().ok().filter(|n| *n > 0).map(ViewId)
}

/// The group whose code is `code`, when one was sent; `Err` says it is closed.
pub fn group_of(w: Ws, code: Option<&str>) -> Result<Option<GroupId>, String> {
    match code.map(str::trim).filter(|c| !c.is_empty()) {
        None => Ok(None),
        Some(c) => w.group_by_code(c).map(Some),
    }
}

/// The Agent Tab of View `view` and its group, if it is open.
fn agent_tab_group(w: Ws, view: ViewId) -> Option<Option<GroupId>> {
    w.tabs.with_untracked(|v| v.iter().find(|t| !t.is_user() && t.view == view).map(|t| t.group))
}

/// The agent's name for group `g`: its chip's, else "Agent".
pub fn actor_of(w: Ws, g: Option<GroupId>) -> String {
    g.and_then(|g| w.group(g)).map_or_else(|| DEFAULT_NAME.to_string(), |g| g.name)
}

/// `target` and `group` of a call, on the UI thread. `changes`: the call
/// changes something, so an Agent Tab needs its group's code. Errors: no
/// `target`; a closed group; a tab closed, or of another group.
pub fn resolve(w: Ws, target: Option<&str>, code: Option<&str>, changes: bool) -> Result<On, String> {
    let named = group_of(w, code)?;
    let Some(t) = target.map(str::trim).filter(|t| !t.is_empty()) else {
        return Err(NEED_TARGET.into());
    };
    if t.eq_ignore_ascii_case(USER) {
        return Ok(On { view: w.shown.get_untracked(), group: named, user: true, actor: actor_of(w, named) });
    }
    let Some(view) = parse_tab(t) else {
        return Err(format!("`target` \"{t}\" is neither an Agent Tab id nor \"user\": {NEED_TARGET}"));
    };
    let Some(g) = agent_tab_group(w, view) else {
        return Err(format!("There is no Agent Tab {t}: it was closed (list_tabs gives your group's tabs)"));
    };
    match named {
        Some(n) if Some(n) != g => return Err(format!("Agent Tab {t} is in another Agent Group: only its own group's code acts on it")),
        None if changes => return Err(NEED_GROUP.into()),
        _ => {}
    }
    Ok(On { view, group: g, user: false, actor: actor_of(w, g) })
}

/// Who made a call, for its line in the app's log (task 8.5): the name of
/// the group it named, filled on the UI thread once known.
#[derive(Clone, Default)]
pub struct Who(Arc<Mutex<Option<String>>>);

impl Who {
    pub fn set(&self, name: String) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(name);
    }

    pub fn get(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// The longest a call waits for its Agent Tab to catch up: past it, the
/// call runs on what was read by then.
pub const CATCH_UP_MAX: Duration = Duration::from_secs(30);

/// How often a call looks whether its Agent Tab caught up.
const CATCH_UP_POLL: Duration = Duration::from_millis(100);

/// The Agent Tabs a call runs on ("being called", `live::call`), each with
/// when it began to catch up (None: it read already); None once the call
/// ended. Filled and let go on the UI thread, in the bridge's order: a tab
/// opened after its call ended (a read that outlived it) is not called.
#[derive(Clone)]
pub struct Calls(Arc<Mutex<Option<Vec<(ViewId, Option<Instant>)>>>>);

impl Default for Calls {
    fn default() -> Self {
        Calls(Arc::new(Mutex::new(Some(Vec::new()))))
    }
}

impl Calls {
    fn list(&self) -> std::sync::MutexGuard<'_, Option<Vec<(ViewId, Option<Instant>)>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// On the UI thread: the call runs on Agent Tab `view` (once per call).
    /// Its Log Space reads until the call ends; a Dormant one is read again
    /// (`reread`; false: the caller reads it itself, as `open_tab` does), on
    /// a Device with Allow devices and that Device's box, as `open_tab`
    /// asks. Not an Agent Tab: nothing.
    pub fn add(&self, w: Ws, view: ViewId, reread: bool) -> Result<(), String> {
        let (ended, had) = {
            let l = self.list();
            (l.is_none(), l.iter().flatten().any(|(v, _)| *v == view))
        };
        if ended || had {
            return Ok(());
        }
        let Some(t) = w.tabs.with_untracked(|v| v.iter().find(|t| !t.is_user() && t.view == view).copied()) else { return Ok(()) };
        let Some(kind) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == t.space).map(|e| e.kind)) else { return Ok(()) };
        let dormant = reread && crate::live::call::is_dormant(w, t.space);
        if dormant && kind == SpaceKind::Live {
            if let Some(dev) = crate::mcp::groups::live_device(w, t.space) {
                gate(w, Level::Devices, Some(&dev)).map_err(|why| format!("Agent Tab {} read nothing since its last call (Dormant): reading it again connects to {dev}. {why}", tab_id(view)))?;
            }
        }
        let since = crate::live::call::begin(w, view);
        if let Some(l) = self.list().as_mut() {
            l.push((view, since));
        }
        if dormant {
            let actor = actor_of(w, t.group);
            match kind {
                SpaceKind::Live => acting(Some(&actor), || crate::state::quietly(|| crate::live::reopen(w, t.space))),
                SpaceKind::Static => w.read_quietly(
                    Some(t.space),
                    Vec::new(),
                    None,
                    Box::new(move |_: Ws, r: Result<u64, String>| {
                        if let Err(e) = r {
                            log::warn!("Agent Tab {}: reading its Log Space again failed: {e}", view.0);
                        }
                    }),
                ),
            }
        }
        Ok(())
    }

    /// Those still to catch up, with when they began.
    fn catching_up(&self) -> Vec<(ViewId, Instant)> {
        self.list().iter().flatten().filter_map(|(v, since)| since.map(|s| (*v, s))).collect()
    }

    /// On the UI thread: the call ended. Its Agent Tabs are no longer
    /// called (they stop reading unless they read for another reason).
    fn end(&self, w: Ws) {
        let ended = self.list().take();
        for (view, _) in ended.unwrap_or_default() {
            crate::live::call::end(w, view);
        }
    }
}

/// A call of a group under way (task 8.4): its chip shows the busy mark
/// until this is dropped, however the call ends (answered, failed, the
/// client gone). The Agent Tabs it runs on ([`Calls`]) stop being called
/// then.
pub struct Busy {
    ui: WsHandle,
    group: Arc<Mutex<Option<GroupId>>>,
    pub calls: Calls,
}

impl Drop for Busy {
    fn drop(&mut self) {
        let (group, calls) = (self.group.clone(), self.calls.clone());
        // After the job that counted the call (the channel keeps the order);
        // a job skipped because the caller went counted nothing.
        self.ui.post(move |w| {
            if let Some(g) = group.lock().unwrap_or_else(|e| e.into_inner()).take() {
                w.group_busy(g, false);
            }
            calls.end(w);
        });
    }
}

impl Busy {
    /// Waits until each Agent Tab the call runs on that read nothing
    /// before caught up (`live::call::caught_up`), at most
    /// [`CATCH_UP_MAX`]; at once when none did.
    pub async fn caught_up(&self) {
        let waiting = self.calls.catching_up();
        if waiting.is_empty() {
            return;
        }
        let end = Instant::now() + CATCH_UP_MAX;
        loop {
            let these = waiting.clone();
            match self.ui.on_ui(move |w| these.iter().all(|(v, since)| crate::live::call::caught_up(w, *v, *since))).await {
                Ok(true) | Err(_) => return,
                Ok(false) => {}
            }
            if Instant::now() >= end {
                log::warn!("MCP call: an Agent Tab did not catch up within {} s; the call runs on what was read", CATCH_UP_MAX.as_secs());
                return;
            }
            tokio::time::sleep(CATCH_UP_POLL).await;
        }
    }
}

/// Starts a call: the group it names by `code`, else the group of its
/// `target` Agent Tab, shows its busy mark while the [`Busy`] lives, and
/// its name goes into `who`. A call of no group counts nothing. `Err`: the
/// code names a closed group.
///
/// Its `target` Agent Tab is being called while the [`Busy`] lives (its
/// Log Space reads); one that read nothing (Warm, Dormant) catches up
/// before this answers (live-tab-watch decision 6).
pub async fn enter(ui: &WsHandle, code: Option<String>, target: Option<String>, who: &Who) -> Result<Busy, String> {
    let busy = Busy { ui: ui.clone(), group: Arc::new(Mutex::new(None)), calls: Calls::default() };
    let (slot, who, calls) = (busy.group.clone(), who.clone(), busy.calls.clone());
    ui.on_ui(move |w| -> Result<(), String> {
        let view = target.as_deref().and_then(parse_tab);
        let g = match group_of(w, code.as_deref())? {
            Some(g) => Some(g),
            None => view.and_then(|v| agent_tab_group(w, v)).flatten(),
        };
        if let Some(g) = g.filter(|g| w.group(*g).is_some()) {
            who.set(actor_of(w, Some(g)));
            w.group_busy(g, true);
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(g);
        }
        if let Some(v) = view {
            calls.add(w, v, true)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;
    busy.caught_up().await;
    Ok(busy)
}

/// How long a call that waits for work may wait: `timeout_s` (default 120,
/// at most 600 seconds).
pub fn timeout_of(timeout_s: Option<u64>) -> std::time::Duration {
    std::time::Duration::from_secs(timeout_s.unwrap_or(DEFAULT_TIMEOUT_S).clamp(1, MAX_TIMEOUT_S))
}

/// `timeout_s` when none is sent.
pub const DEFAULT_TIMEOUT_S: u64 = 120;
/// The longest `timeout_s`.
pub const MAX_TIMEOUT_S: u64 = 600;

/// What a call that waited past its `timeout_s` says: the work goes on.
pub fn still_running(what: &str) -> String {
    format!("{what} is still running in the app after the wait (`timeout_s`): it was not cancelled. Call get_state to see how it goes, or call again with a longer `timeout_s` (at most {MAX_TIMEOUT_S}).")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_ids_read_back() {
        assert_eq!(parse_tab(&tab_id(ViewId(7))), Some(ViewId(7)));
        assert_eq!(parse_tab("tab-3"), Some(ViewId(3)));
        assert_eq!(parse_tab(" 12 "), Some(ViewId(12)));
        assert_eq!(parse_tab("0"), None, "0 is the user's View, never an Agent Tab");
        assert_eq!(parse_tab("user"), None);
        assert_eq!(parse_tab("-1"), None);
    }

    #[test]
    fn timeouts_are_bounded() {
        assert_eq!(timeout_of(None).as_secs(), 120);
        assert_eq!(timeout_of(Some(10)).as_secs(), 10);
        assert_eq!(timeout_of(Some(9999)).as_secs(), 600);
        assert_eq!(timeout_of(Some(0)).as_secs(), 1);
    }
}
