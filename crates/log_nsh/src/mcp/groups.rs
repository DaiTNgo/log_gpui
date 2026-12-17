//! The tools of Agent Groups (openspec `agent-group-mcp`, tasks 7.1–7.3;
//! ADR-0025): `open_group`, `open_tab`, `list_tabs`, `close_tab`.
//!
//! `open_tab` opens an Agent Tab in the agent's group on a Log Space that
//! exists (`space`, one of its files alone with `file`), or on files of this
//! computer (`paths`), which become a new Log Space as when the user opens
//! them, marked as made by the agent. Nothing shows and the user's tabs stay
//! as they are (unless the group follows its agent). The call returns once
//! the Agent Tab has its lines (the files read), or with why not, or past
//! `timeout_s` saying it is still reading (the read goes on).
//!
//! An Agent Tab reads only while a call runs on it, unless it shows or is
//! on Watch (live-tab-watch decision 6): `open_tab` with `watch` puts it on
//! Watch (at most 3 tabs, the user's counted; refused, the tab still opens
//! and the answer says why). `list_tabs` gives each tab's Watch.

use crate::agent_group::TABS_MAX;
use crate::cmd_ctx::acting;
use crate::mcp::bridge::{BridgeError, WsHandle};
use crate::mcp::gate::{Level, gate};
use crate::mcp::target::{self, Calls, Who, enter, parse_tab, resolve, still_running, tab_id, timeout_of};
use crate::saved::{SourceSpec, SpaceKind};
use crate::state::{GroupId, ViewId, Ws};
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::path::PathBuf;

pub const OPEN_GROUP_DESC: &str = "Open your Agent Group: your own tabs in the log_nsh window, drawn together on its tab bar under your name, where you work beside the user without changing what they look at. Gives `group`, a code: send it with open_tab, list_tabs, close_tab and run_command on your tabs (it works across reconnects until the user closes the group). At most 4 groups at once. Needs Allow control (Settings › Agents).";

pub const OPEN_TAB_DESC: &str = "Open an Agent Tab in your group: its own Search, Filter, Time Range, columns and selected line over a Log Space's lines, working while it is not shown. Give `space` (a Log Space's id from get_state; `file` for one of its files alone), or `paths` (files on this computer: a new Log Space, as when the user opens them; `kind` static or live). One tab per Log Space and file in a group (the same call gives the tab it has); at most 8 tabs. Returns when the lines are read: `tab` (the id to use as `target`) and `rows`. Changes nothing the user looks at. Needs Allow control. \
On a live Log Space an Agent Tab reads new lines only while one of your calls runs on it (or while the user looks at that Log Space): between calls it reads nothing, and your next call on it first catches up on every line written meanwhile, then runs. To wait for something to appear (an error, a line), turn on `watch`: the tab then reads continuously, as a tab the user puts on Watch. At most 3 tabs are on Watch at once, the user's counted: past that the tab opens without Watch and the answer says so (`watch_refused`) with the tabs on Watch. A Log Space following a Remote Command (such as `kubectl logs -f`) always reads while a tab of it is open: no `watch` needed. Turn Watch off with run_command `live.watch` (`on`: false) when done.";

pub const LIST_TABS_DESC: &str = "Your group's Agent Tabs in order, each with its id (`tab`, the `target` of your calls), its Log Space, file, row count, Search and `watch` (on Watch: it reads while not shown; otherwise a live tab catches up only when called). Changes nothing.";

pub const CLOSE_TAB_DESC: &str = "Close one of your Agent Tabs (`target` its id, with `group`), or with `target` \"user\" the tab the user is looking at (only when the user asked). The Log Space stays. Needs Allow control.";

/// Arguments of `open_group`.
#[derive(serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct OpenGroup {
    /// Your name as the user should see it on the group's chip (your client's, such as "Claude Code"). Default "Agent".
    #[serde(default)]
    pub name: Option<String>,
}

/// Arguments of `open_tab`.
#[derive(serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct OpenTab {
    /// Your group's code (from open_group).
    pub group: String,
    /// A Log Space's id (from get_state). Give this or `paths`.
    #[serde(default)]
    pub space: Option<u64>,
    /// With `space`: one of its files alone (its name, as get_state lists it), a File View.
    #[serde(default)]
    pub file: Option<String>,
    /// Files or folders on this computer, absolute paths (or ~/…): opened as a new Log Space, as the user would. Give this or `space`.
    #[serde(default)]
    pub paths: Option<Vec<String>>,
    /// With `paths`: "static" (default; read them as they are) or "live" (follow them as they grow).
    #[serde(default)]
    pub kind: Option<String>,
    /// With `paths`: the new Log Space's name (default: after its files).
    #[serde(default)]
    pub name: Option<String>,
    /// How many seconds to wait for the files to be read: default 120, at most 600. Past it the call says the read is still running; it goes on.
    #[serde(default)]
    pub timeout_s: Option<u64>,
    /// Put the Agent Tab on Watch (live Log Spaces only; default off): it reads new lines continuously, not only while your calls run on it. Turn it on to wait for something to appear. At most 3 tabs on Watch, the user's counted.
    #[serde(default)]
    pub watch: bool,
}

/// Arguments of `list_tabs`.
#[derive(serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct ListTabs {
    /// Your group's code (from open_group).
    pub group: String,
}

/// Arguments of `close_tab`.
#[derive(serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct CloseTab {
    /// The Agent Tab to close (its id from open_tab or list_tabs), or "user" for the tab the user is looking at. Required.
    #[serde(default)]
    pub target: Option<String>,
    /// Your group's code: needed when `target` is an Agent Tab.
    #[serde(default)]
    pub group: Option<String>,
}

/// One Agent Tab as `open_tab` and `list_tabs` give it.
pub(crate) fn tab_json(w: Ws, view: ViewId) -> Option<Value> {
    let t = w.tabs.with_untracked(|v| v.iter().find(|t| !t.is_user() && t.view == view).copied())?;
    let v = w.view(view)?;
    let (name, kind, made_by, names) = w.spaces.with_untracked(|s| s.iter().find(|e| e.id == t.space).map(|e| (e.name.clone(), e.kind, e.made_by.clone(), e.names.clone())))?;
    let rows = v.file.with_untracked(|f| f.as_ref().map(|f| f.space.len()));
    let query = v.query.get_untracked();
    Some(json!({
        "tab": tab_id(view),
        "space": t.space,
        "name": name,
        "kind": if kind == SpaceKind::Live { "live" } else { "static" },
        "file": t.part.and_then(|i| names.get(i).cloned()),
        "rows": rows,
        "reading": rows.is_none(),
        "search": (!query.trim().is_empty()).then_some(query),
        "filtered": v.filter.with_untracked(|f| f.is_applied()),
        "made_by": made_by,
        "watch": t.watch,
    }))
}

/// `open_group`, on the UI thread.
fn open_group_on(w: Ws, name: Option<String>) -> Result<Value, String> {
    gate(w, Level::Control, None)?;
    let (g, code) = w.open_group(name)?;
    let name = w.group(g).map(|g| g.name).unwrap_or_default();
    log::info!("MCP Agent Group opened: \"{name}\"");
    Ok(json!({ "group": code, "name": name, "tabs_max": TABS_MAX }))
}

pub async fn open_group(ui: &WsHandle, a: OpenGroup, who: &Who) -> Result<Value, String> {
    let out = ui.on_ui(move |w| open_group_on(w, a.name)).await.map_err(|e| e.to_string())??;
    if let Some(n) = out["name"].as_str() {
        who.set(n.to_string());
    }
    Ok(out)
}

/// `list_tabs`, on the UI thread.
fn list_on(w: Ws, code: &str) -> Result<Value, String> {
    let g = w.group_by_code(code)?;
    let group = w.group(g).ok_or("This Agent Group is closed.")?;
    let tabs: Vec<Value> = w.group_tabs(g).into_iter().filter_map(|(_, t)| tab_json(w, t.view)).collect();
    Ok(json!({ "name": group.name, "follow": group.follow, "tabs": tabs, "tabs_max": TABS_MAX }))
}

pub async fn list_tabs(ui: &WsHandle, a: ListTabs, who: &Who) -> Result<Value, String> {
    let _busy = enter(ui, Some(a.group.clone()), None, who).await?;
    ui.on_ui(move |w| list_on(w, &a.group)).await.map_err(|e| e.to_string())?
}

/// `close_tab`, on the UI thread.
fn close_on(w: Ws, a: CloseTab) -> Result<Value, String> {
    gate(w, Level::Control, None)?;
    let on = resolve(w, a.target.as_deref(), a.group.as_deref(), true)?;
    if !on.user {
        w.close_agent_tab(on.view)?;
        return Ok(json!({ "closed": tab_id(on.view) }));
    }
    // The tab the user is looking at: a page (Settings, a Device…), or a log tab.
    if let Some(p) = w.page.get_untracked() {
        let title = p.label();
        acting(Some(&on.actor), || {
            w.close_page(&p);
            w.say(format!("Closed {title}"));
        });
        return Ok(json!({ "closed": "user", "page": title }));
    }
    let Some(i) = w.shown_tab() else { return Err("No tab is shown: there is nothing to close.".into()) };
    let name = w.tabs.with_untracked(|v| v.get(i).map(|t| t.space)).and_then(|id| w.name_of(id)).unwrap_or_default();
    acting(Some(&on.actor), || {
        w.close_tab(i);
        w.say(format!("Closed the tab {name}"));
    });
    Ok(json!({ "closed": "user", "name": name }))
}

pub async fn close_tab(ui: &WsHandle, a: CloseTab, who: &Who) -> Result<Value, String> {
    // No `target` here: a tab about to close is not read (caught up) first.
    let _busy = enter(ui, a.group.clone(), None, who).await?;
    ui.on_ui(move |w| close_on(w, a)).await.map_err(|e| e.to_string())?
}

// ----- open_tab -------------------------------------------------------------

/// How `open_tab` goes, on the UI thread: the Agent Tab once it is open
/// (its lines may still be read), or why not. Written later by a read.
type Opened = Signal<Option<Result<ViewId, String>>>;

/// The paths an agent sent, checked before anything opens: absolute (or
/// `~/…`) and there. `Err`: the first that is not.
fn checked_paths(paths: &[String]) -> Result<Vec<PathBuf>, String> {
    if paths.is_empty() {
        return Err("`paths` is empty: give the files to open".into());
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    paths
        .iter()
        .map(|p| {
            let t = p.trim();
            let path = match (t.strip_prefix("~/"), &home) {
                (Some(rest), Some(h)) => h.join(rest),
                _ => PathBuf::from(t),
            };
            if !path.is_absolute() {
                return Err(format!("\"{t}\" is not an absolute path: give the whole path (or ~/…)"));
            }
            if std::fs::metadata(&path).is_err() {
                return Err(format!("\"{t}\": there is no such file or folder on this computer"));
            }
            Ok(path)
        })
        .collect()
}

/// The Static Log Space made of exactly the files `paths` (any order), if
/// there is one: opening them again opens it, as for the user.
fn same_files(w: Ws, paths: &[PathBuf]) -> Option<u64> {
    let key = |ps: Vec<PathBuf>| {
        let mut v: Vec<PathBuf> = ps.into_iter().map(|p| p.canonicalize().unwrap_or(p)).collect();
        v.sort();
        v
    };
    let mine = key(paths.to_vec());
    w.spaces.with_untracked(|v| {
        v.iter()
            .filter(|e| e.kind == SpaceKind::Static && !e.sources.is_empty())
            .find(|e| e.sources.iter().all(|s| matches!(s, SourceSpec::Local(_))) && key(e.sources.iter().filter_map(SourceSpec::local_path).collect()) == mine)
            .map(|e| e.id)
    })
}

/// The Device a Live Log Space follows, from its sources (None: this computer).
pub(crate) fn live_device(w: Ws, id: u64) -> Option<String> {
    w.spaces.with_untracked(|v| {
        v.iter().find(|e| e.id == id).and_then(|e| {
            e.sources.iter().find_map(|s| match s {
                SourceSpec::RemoteFile { device, .. }
                | SourceSpec::RemoteCommand { device, .. }
                | SourceSpec::LiveGlob { device, .. }
                | SourceSpec::BrowserTab { device, .. }
                | SourceSpec::UrlPattern { device, .. }
                | SourceSpec::Logcat { device, .. } => Some(device.clone()),
                _ => None,
            })
        })
    })
    .filter(|d| d != crate::os_words::LOCAL_DEVICE)
}

/// Group `g`'s Agent Tab on the Log Space `id` (file `part`), opened (or
/// the one it has), its lines read first if no tab reads them. `opened`
/// gets it, or why not. The call runs on it (`calls`): it reads until the
/// call ends, a Warm or Dormant one catching up first (live-tab-watch
/// decision 6).
fn open_on_space(w: Ws, g: GroupId, actor: &str, id: u64, part: Option<usize>, opened: Opened, calls: &Calls) -> Result<(), String> {
    let Some((kind, loaded)) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| (e.kind, e.loaded.is_some()))) else {
        return Err(format!("There is no Log Space {id}: get_state lists the Log Spaces and their ids."));
    };
    if !loaded && kind == SpaceKind::Live {
        // Following again on a Device: Allow devices and that Device's box.
        if let Some(dev) = live_device(w, id) {
            gate(w, Level::Devices, Some(&dev))?;
        }
    }
    let had = w.agent_tab(g, id, part);
    let view = w.open_group_tab(g, id, part)?;
    w.agent_touched(g, view);
    if loaded || had.is_some() {
        // A tab it had on a Dormant Log Space: read again by the call.
        calls.add(w, view, true)?;
        opened.set(Some(Ok(view)));
        return Ok(());
    }
    // Read below: the call keeps a Live one reading while it runs.
    calls.add(w, view, false)?;
    match kind {
        // Followed again from its sources; its lines come with the next pump.
        SpaceKind::Live => {
            acting(Some(actor), || crate::state::quietly(|| crate::live::reopen(w, id)));
            opened.set(Some(Ok(view)));
        }
        SpaceKind::Static => w.read_quietly(
            Some(id),
            Vec::new(),
            None,
            Box::new(move |w: Ws, r: Result<u64, String>| match r {
                Ok(_) => {
                    opened.try_set(Some(Ok(view)));
                }
                Err(e) => {
                    // Nothing stays of a tab that could not read.
                    let _ = w.close_agent_tab(view);
                    opened.try_set(Some(Err(e)));
                }
            }),
        ),
    }
    Ok(())
}

/// Starts `open_tab` on the UI thread: `Ok(opened)` to wait on, or why not.
/// The call runs on the Agent Tab once it is open (`calls`).
fn start_open(w: Ws, a: OpenTab, paths: Option<Vec<PathBuf>>, live: bool, calls: Calls) -> Result<Opened, String> {
    gate(w, Level::Control, None)?;
    let g = w.group_by_code(&a.group)?;
    let actor = target::actor_of(w, Some(g));
    let opened: Opened = signal(None);
    let Some(paths) = paths else {
        let id = a.space.ok_or("give `space` or `paths`")?;
        let part = match a.file.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
            None => None,
            Some(f) => {
                let names = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| e.names.clone())).unwrap_or_default();
                match names.iter().position(|n| n == f) {
                    Some(i) => Some(i),
                    None => return Err(format!("Log Space {id} has no file \"{f}\": its files are {}", names.join(", "))),
                }
            }
        };
        if a.watch && w.spaces.with_untracked(|v| v.iter().any(|e| e.id == id && e.kind == SpaceKind::Static)) {
            return Err(WATCH_STATIC.into());
        }
        open_on_space(w, g, &actor, id, part, opened, &calls)?;
        return Ok(opened);
    };
    if w.group_tabs(g).len() >= TABS_MAX {
        // Refused before anything is read or made.
        return Err(format!("The Agent Group \"{actor}\" already has {TABS_MAX} Agent Tabs, the most a group can have: close one (close_tab) before opening another."));
    }
    if live {
        // Followed on this computer as they grow; nothing shows.
        let before = w.next_id.get_untracked();
        let name = a.name.clone();
        let toast = w.toast.with_untracked(|t| t.as_ref().map(|t| t.seq));
        acting(Some(&actor), || crate::state::quietly(|| crate::live::follow_local(w, paths, None, name, Vec::new())));
        if !untracked(|| crate::live::is_live(w, before)) {
            let why = w.toast.with_untracked(|t| t.as_ref().filter(|t| Some(t.seq) != toast).map(|t| t.text.clone()));
            return Err(why.unwrap_or_else(|| "Could not follow those files".into()));
        }
        crate::left_dock::set_made_by(w, before, Some(actor.clone()));
        let view = w.open_group_tab(g, before, None)?;
        w.agent_touched(g, view);
        calls.add(w, view, false)?;
        opened.set(Some(Ok(view)));
        return Ok(opened);
    }
    if let Some(id) = same_files(w, &paths) {
        open_on_space(w, g, &actor, id, None, opened, &calls)?;
        return Ok(opened);
    }
    let then_actor = actor.clone();
    w.read_quietly(
        None,
        paths,
        a.name.clone(),
        Box::new(move |w: Ws, r: Result<u64, String>| {
            let r = r.and_then(|id| {
                crate::left_dock::set_made_by(w, id, Some(then_actor.clone()));
                let name = w.name_of(id).unwrap_or_default();
                // A new Log Space in the sidebar: the user is told who made it.
                acting(Some(&then_actor), || w.say(format!("Opened {name}")));
                let view = w.open_group_tab(g, id, None)?;
                w.agent_touched(g, view);
                calls.add(w, view, false)?;
                Ok(view)
            });
            opened.try_set(Some(r));
        }),
    );
    Ok(opened)
}

/// Whether `open_tab` is done: the Agent Tab with its lines, or why not.
fn open_done(w: Ws, s: &Result<Opened, String>) -> Option<Result<Value, String>> {
    let opened = match s {
        Err(e) => return Some(Err(e.clone())),
        Ok(o) => *o,
    };
    match opened.get()? {
        Err(e) => Some(Err(e)),
        Ok(view) => {
            let Some(v) = w.view(view) else { return Some(Err("The Agent Tab was closed while its lines were read.".into())) };
            // Its lines: once its Log Space is read (and a File View's file made).
            v.file.with(|f| f.is_some()).then(|| untracked(|| tab_json(w, view)).ok_or_else(|| "The Agent Tab was closed.".to_string()))
        }
    }
}

pub async fn open_tab(ui: &WsHandle, a: OpenTab, who: &Who) -> Result<Value, String> {
    let paths = match (&a.space, &a.paths) {
        (Some(_), Some(_)) => return Err("give `space` or `paths`, not both".into()),
        (None, None) => return Err("give `space` (a Log Space's id from get_state) or `paths` (files on this computer)".into()),
        (None, Some(p)) => Some(checked_paths(p)?),
        (Some(_), None) => None,
    };
    if a.file.is_some() && a.space.is_none() {
        return Err("`file` goes with `space`: one file of a Log Space that exists".into());
    }
    let live = match a.kind.as_deref().map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        None | Some("") | Some("static") => false,
        Some("live") if paths.is_some() => true,
        Some("live") => return Err("`kind` goes with `paths`: a Log Space that exists keeps its kind".into()),
        Some(other) => return Err(format!("`kind` \"{other}\": use static or live")),
    };
    if a.watch && paths.is_some() && !live {
        return Err(WATCH_STATIC.into());
    }
    let watch = a.watch;
    let timeout = timeout_of(a.timeout_s);
    let busy = enter(ui, Some(a.group.clone()), None, who).await?;
    let calls = busy.calls.clone();
    let out = match ui.on_ui_until(move |w| start_open(w, a, paths, live, calls), open_done, timeout).await {
        Ok(r) => r?,
        Err(BridgeError::StillRunning) => return Err(still_running("Reading the files")),
        Err(e) => return Err(e.to_string()),
    };
    let Some(view) = out["tab"].as_str().and_then(parse_tab) else { return Ok(out) };
    // Watch first: on it, the tab reads anyway while it catches up.
    let refused = if watch { ui.on_ui(move |w| watch_on(w, view)).await.map_err(|e| e.to_string())? } else { None };
    // A Warm or Dormant Log Space: what was written meanwhile, before the answer.
    busy.caught_up().await;
    let mut out = ui.on_ui(move |w| untracked(|| tab_json(w, view))).await.map_err(|e| e.to_string())?.unwrap_or(out);
    if let Some(why) = refused {
        out["watch_refused"] = Value::String(why);
    }
    Ok(out)
}

/// Why `watch` is refused on a Static Log Space.
const WATCH_STATIC: &str = "`watch` needs a live Log Space: a static one does not grow (open it without `watch`)";

/// `open_tab`'s `watch`, on the UI thread: Agent Tab `view` goes on Watch.
/// Some(why) when it could not (3 tabs on Watch already, named; a Remote
/// Command's Log Space, which reads anyway): it stays open without.
fn watch_on(w: Ws, view: ViewId) -> Option<String> {
    let i = w.tabs.with_untracked(|v| v.iter().position(|t| !t.is_user() && t.view == view))?;
    match crate::live::set_watch(w, i, true) {
        Ok(()) => None,
        Err(e) if e == crate::live::WATCH_FULL => Some(format!("Opened without Watch: {}", crate::live::watch_full(w))),
        Err(e) => Some(format!("Opened without Watch: {e}")),
    }
}
