//! Agent Tabs' Views reached from tests (`tests/agent_tab_views.rs`, task
//! 2.8 of the openspec change `agent-group-mcp`): a bridge of its own onto
//! the UI thread, as `mcp::rows::testing` has, and what a test does there
//! (open an Agent Tab, set its Search or Filter, read what it found).
//! `view` None is the user's View (the window's own signals).

use crate::mcp::bridge::{WsBridge, WsHandle};
use crate::state::{GroupId, TabView, ViewId, Ws};
use log_core::filter::{FilterPass, ValueState};
use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static WANTED: AtomicBool = AtomicBool::new(false);
static HANDLE: Mutex<Option<WsHandle>> = Mutex::new(None);
thread_local! {
    static BRIDGE: RefCell<Option<WsBridge>> = const { RefCell::new(None) };
}

/// The next window starts a bridge (call before the engine starts).
pub fn enable() {
    WANTED.store(true, Ordering::Relaxed);
}

/// Called by the root component: starts the bridge if a test wants it.
pub(crate) fn install(w: Ws) {
    if WANTED.load(Ordering::Relaxed) {
        let b = crate::mcp::bridge::start(w);
        *HANDLE.lock().unwrap() = Some(b.handle());
        BRIDGE.with(|s| *s.borrow_mut() = Some(b));
    }
}

fn handle() -> WsHandle {
    HANDLE.lock().unwrap().clone().expect("view_testing::enable() before the app starts")
}

async fn on_ui<T: Send + 'static>(f: impl FnOnce(Ws) -> T + Send + 'static) -> T {
    handle().on_ui(f).await.expect("the UI thread answers")
}

fn view_of(w: Ws, view: Option<u32>) -> TabView {
    w.view(view.map_or(ViewId::USER, ViewId)).expect("no such View")
}

/// What a View holds and has worked out, as a test reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    /// The Log Space it shows, as read (None: not read).
    pub space: Option<u64>,
    pub query: String,
    pub regex: bool,
    /// Search's Matches (rows), and whether a scan is still waiting.
    pub matches: Vec<usize>,
    pub searching: bool,
    /// The rows that pass the Filter (None: every row, or not worked out yet).
    pub passing: Option<Vec<usize>>,
    /// The lines its Focus Tabs list.
    pub listed: Vec<usize>,
    pub selected: Option<usize>,
}

/// The id of the Log Space the log tab shows.
pub async fn shown_space() -> Option<u64> {
    on_ui(|w| w.file.with_untracked(|f| f.as_ref().map(|f| f.id))).await
}

/// Opens (or gives) the Agent Tab of group `group` on the Log Space `space`: its View id.
pub async fn open_agent_tab(group: u32, space: u64) -> Option<u32> {
    on_ui(move |w| w.open_agent_tab(GroupId(group), space, None).map(|v| v.0)).await
}

/// Sets View `view`'s Search field and Regex switch.
pub async fn set_search(view: Option<u32>, query: &str, regex: bool) {
    let query = query.to_string();
    on_ui(move |w| {
        let v = view_of(w, view);
        v.regex.set(regex);
        v.query.set(query);
    })
    .await
}

/// Shows only `value` of column `key` in View `view`'s Filter (other values as they were).
pub async fn show_only(view: Option<u32>, key: &str, value: &str) {
    let (key, value) = (key.to_string(), value.to_string());
    on_ui(move |w| {
        let v = view_of(w, view);
        let mut f = v.filter.get_untracked();
        f.set_value(&key, &value, ValueState::Show);
        v.filter.set(f);
    })
    .await
}

/// Selects line `n` of View `view` (an Agent Tab's: nothing scrolls).
pub async fn select(view: Option<u32>, n: usize) {
    on_ui(move |w| view_of(w, view).selected.set(Some(n))).await
}

/// What View `view` holds now.
pub async fn seen(view: Option<u32>) -> Seen {
    on_ui(move |w| {
        let v = view_of(w, view);
        let (matches, compiled) = v.found.with_untracked(|m| (m.rows.to_vec(), m.compiled.is_some()));
        Seen {
            space: v.file.with_untracked(|f| f.as_ref().map(|f| f.id)),
            query: v.query.get_untracked(),
            regex: v.regex.get_untracked(),
            matches: if compiled { matches } else { Vec::new() },
            searching: v.pending.get_untracked(),
            passing: v.passing.with_untracked(|p| match p.as_ref().map(|p| &p.rows) {
                Some(FilterPass::Rows(r)) => Some(r.to_vec()),
                _ => None,
            }),
            listed: v.listed.with_untracked(|l| l.rows.to_vec()),
            selected: v.selected.get_untracked(),
        }
    })
    .await
}

/// The tabs: each one's Log Space and Agent Group (None: the user's).
pub async fn tabs() -> Vec<(u64, Option<u32>)> {
    on_ui(|w| w.tabs.with_untracked(|v| v.iter().map(|t| (t.space, t.group.map(|g| g.0))).collect())).await
}

/// Closes the user's tab of the Log Space `space`.
pub async fn close_user_tab(space: u64) {
    on_ui(move |w| {
        if let Some(i) = w.tabs.with_untracked(|v| v.iter().position(|t| t.is_user() && t.space == space && t.part.is_none())) {
            w.close_tab(i);
        }
    })
    .await
}

/// Whether the Log Space `space` keeps its lines read.
pub async fn is_loaded(space: u64) -> bool {
    on_ui(move |w| w.spaces.with_untracked(|v| v.iter().any(|e| e.id == space && e.loaded.is_some()))).await
}

/// Every Command of the registry that asks but takes no `args` (task 4.8).
pub async fn asking_without_args() -> Vec<String> {
    on_ui(|w| w.palette.commands.with_untracked(|v| crate::palette_ui::asking_without_args(v))).await
}

/// Runs Command `id` on View `view` with `args`, as an agent named "test"
/// (where the Command Palette would not list it, refused with the reason).
pub async fn run_command(view: Option<u32>, id: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    let id = id.to_string();
    on_ui(move |w| {
        let c = w.palette.commands.with_untracked(|v| v.iter().find(|c| *c.id == *id).cloned()).ok_or_else(|| format!("no command {id}"))?;
        let view = view.map_or(ViewId::USER, ViewId);
        crate::palette_ui::available(w, view, &c).map_err(str::to_string)?;
        crate::cmd_args::check(Some(&args), c.args)?;
        c.call(&crate::cmd_ctx::Ctx::on(w, view, args, Some("test".into())))
    })
    .await
}
