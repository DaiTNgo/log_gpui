//! Agent Groups (ADR-0025, design `agent-group-mcp` decisions 6 and 10):
//! the table of the groups an agent opened through the MCP Server, each
//! with the code the agent names it by, its name and colour, Follow agent
//! and whether one of its calls is under way; opening and closing their
//! Agent Tabs; Follow agent; "Apply to my view". For the session only:
//! nothing here is written to `spaces.json` (a tab with a group never is).
//!
//! A group's Agent Tabs are the tabs in `Ws::tabs` that carry its key
//! (`TabRef::group`), in tab order: the table does not keep a second list.

use crate::kit::pal;
use crate::saved::{TabRef, ViewState};
use crate::state::{Cols, GroupId, Undo, ViewId, Ws};
use log_core::filter::FilterState;
use nsh_core::prelude::*;

/// The most Agent Groups open at once.
pub const GROUPS_MAX: usize = 4;
/// The most Agent Tabs in one Agent Group.
pub const TABS_MAX: usize = 8;
/// A group's name when the agent gives none.
pub const DEFAULT_NAME: &str = "Agent";

/// One Agent Group.
#[derive(Clone, PartialEq, Debug)]
pub struct AgentGroup {
    pub id: GroupId,
    /// What the agent sends to name it in its later calls: 128 random bits,
    /// as 32 hex digits. Whoever holds it acts on the group (it sits behind
    /// the server's token, design decision 6).
    pub code: String,
    /// The MCP client's name ("Claude Code"), on its chip.
    pub name: String,
    /// Its colour: a place in [`group_colors`], not taken by another open group.
    pub color: usize,
    /// Follow agent: a call that changes one of its Agent Tabs shows that tab.
    /// Off at first; the user going to another tab turns it off.
    pub follow: bool,
    /// Calls of its agent under way (the chip's busy mark while above 0).
    pub busy: u32,
    /// Its Agent Tabs show on the tab bar (false: folded into its chip).
    pub open: bool,
}

/// The Agent Groups of the window, in the order they were opened.
#[derive(Clone, Copy)]
pub struct Groups {
    pub list: Signal<Vec<AgentGroup>>,
    /// The key the next group gets: never one used before in the session.
    next: Signal<u32>,
}

impl Groups {
    pub fn new() -> Self {
        Groups { list: signal(Vec::new()), next: signal(1) }
    }
}

/// A new group code: 128 random bits, as 32 hex digits.
fn new_code() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| format!("Could not make a group code: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// What "Apply to my view" copies, and its Undo puts back: Search, its
/// Regex, the Filter (with the columns of its panel), its Time Range, and
/// the columns.
#[derive(Clone, PartialEq)]
pub struct ViewLooks {
    pub query: String,
    pub regex: bool,
    pub filter: FilterState,
    pub filter_columns: Vec<String>,
    pub time_from: String,
    pub time_to: String,
    pub cols: Cols,
    pub det_cols: Vec<String>,
}

impl ViewLooks {
    fn of_kept(v: &ViewState) -> Self {
        ViewLooks {
            query: v.query.clone(),
            regex: v.regex,
            filter: v.filter.clone(),
            filter_columns: v.filter_columns.clone(),
            time_from: v.time_from.clone(),
            time_to: v.time_to.clone(),
            cols: v.cols.clone(),
            det_cols: v.det_cols.clone(),
        }
    }

    fn into_kept(self, v: &mut ViewState) {
        v.query = self.query;
        v.regex = self.regex;
        v.filter = self.filter;
        v.filter_columns = self.filter_columns;
        v.time_from = self.time_from;
        v.time_to = self.time_to;
        v.cols = self.cols;
        v.det_cols = self.det_cols;
    }
}

/// How far a colour used again moves toward the text colour, so it still
/// differs from its first use.
const REPEAT_TOWARD_FG: f32 = 0.45;
/// How far apart two group colours must be (RGB distance) to tell apart.
const COLOR_APART: f32 = 64.0;

fn apart(a: u32, b: u32) -> bool {
    let d = |s: u32| ((a >> s & 0xFF) as f32 - (b >> s & 0xFF) as f32).powi(2);
    (d(16) + d(8) + d(0)).sqrt() >= COLOR_APART
}

/// The four Agent Group colours of the Theme in use, in the order groups
/// take them. Tokens first (the palette's rule): the Syntax Color hues the
/// Theme already keeps clear of red, amber and the accent (SYN_IDENT,
/// SYN_NUMBER, SYN_STRING), then its ANSI magenta, cyan and green, then
/// PLACEHOLDER; a hue too near red (errors), amber (warnings), the accent
/// (what is pressed or chosen) or a colour already taken is passed over.
/// Each is made `readable` on the tab bar's ground. A Theme with fewer
/// hues than that has the first ones again, moved toward the text colour.
pub fn group_colors() -> [u32; GROUPS_MAX] {
    let bg = pal::CHROME.get();
    let meaning = [pal::ERROR.get(), pal::WARN.get(), pal::WARN_TEXT.get(), pal::ACCENT.get()];
    let tried = [pal::SYN_IDENT.get(), pal::SYN_NUMBER.get(), pal::SYN_STRING.get(), pal::ANSI[5].get(), pal::ANSI[6].get(), pal::ANSI[2].get(), pal::PLACEHOLDER.get(), pal::ANSI[13].get(), pal::ANSI[14].get()];
    let mut out: Vec<u32> = Vec::with_capacity(GROUPS_MAX);
    for c in tried {
        if out.len() == GROUPS_MAX {
            break;
        }
        let c = crate::ansi::readable(c, bg);
        if meaning.iter().chain(out.iter()).all(|&o| apart(o, c)) {
            out.push(c);
        }
    }
    if out.is_empty() {
        out.push(crate::ansi::readable(pal::SYN_IDENT.get(), bg));
    }
    let hues = out.len();
    while out.len() < GROUPS_MAX {
        let base = out[out.len() % hues];
        out.push(crate::ansi::readable(pal::blend(base, pal::FG.get(), REPEAT_TOWARD_FG), bg));
    }
    [out[0], out[1], out[2], out[3]]
}

/// The colour of a group's place `i` (its `AgentGroup::color`).
// For `get_state` (agent-group-mcp task 7.6).
#[allow(dead_code)]
pub fn group_color(i: usize) -> u32 {
    group_colors()[i % GROUPS_MAX]
}

impl Ws {
    /// Opens an Agent Group named `name` ("Agent" when None or blank): its
    /// key and code. Refused while [`GROUPS_MAX`] are open.
    // Called by the MCP tools (agent-group-mcp tasks 7, 8.4) and tests.
    #[allow(dead_code)]
    pub fn open_group(self, name: Option<String>) -> Result<(GroupId, String), String> {
        let list = self.groups.list;
        if list.with_untracked(|v| v.len()) >= GROUPS_MAX {
            return Err(format!("There are already {GROUPS_MAX} Agent Groups open, the most there can be: ask the user to close one (its chip's menu, Close group) before opening another."));
        }
        let code = new_code()?;
        let id = GroupId(self.groups.next.get_untracked());
        self.groups.next.set(id.0 + 1);
        let name = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| DEFAULT_NAME.to_string());
        // The first colour no open group has: two groups never share one.
        let taken: Vec<usize> = list.with_untracked(|v| v.iter().map(|g| g.color).collect());
        let color = (0..GROUPS_MAX).find(|c| !taken.contains(c)).unwrap_or(0);
        list.update(|v| v.push(AgentGroup { id, code: code.clone(), name, color, follow: false, busy: 0, open: true }));
        Ok((id, code))
    }

    /// The group an agent names by `code`; the error says it was closed.
    // Called by the MCP tools (agent-group-mcp tasks 7, 8.4) and tests.
    #[allow(dead_code)]
    pub fn group_by_code(self, code: &str) -> Result<GroupId, String> {
        let code = code.trim();
        self.groups
            .list
            .with_untracked(|v| v.iter().find(|g| g.code == code).map(|g| g.id))
            .ok_or_else(|| "This Agent Group is closed: the user closed it, or the app started again. Open a new one with open_group.".to_string())
    }

    /// Group `id` as it is now (None: closed).
    pub fn group(self, id: GroupId) -> Option<AgentGroup> {
        self.groups.list.with_untracked(|v| v.iter().find(|g| g.id == id).cloned())
    }

    /// The Agent Tabs of group `id`: each one's place in `Ws::tabs` and tab, in tab order.
    // Called by the MCP tools (agent-group-mcp tasks 7, 8.4) and tests.
    #[allow(dead_code)]
    pub fn group_tabs(self, id: GroupId) -> Vec<(usize, TabRef)> {
        self.tabs.with_untracked(|v| v.iter().copied().enumerate().filter(|(_, t)| t.group == Some(id)).collect())
    }

    /// Changes group `id` (nothing if it is closed).
    fn change_group(self, id: GroupId, f: impl FnOnce(&mut AgentGroup)) {
        if self.groups.list.with_untracked(|v| v.iter().any(|g| g.id == id)) {
            self.groups.list.update(|v| {
                if let Some(g) = v.iter_mut().find(|g| g.id == id) {
                    f(g);
                }
            });
        }
    }

    /// Opens an Agent Tab of group `id` on the Log Space `space` (or its file
    /// `part` alone), or gives the one the group has there: its View. Nothing
    /// shows ([`Ws::open_agent_tab`]). Refused when the group is closed, has
    /// [`TABS_MAX`] tabs already, or there is no such Log Space.
    // Called by the MCP tools (agent-group-mcp tasks 7, 8.4) and tests.
    #[allow(dead_code)]
    pub fn open_group_tab(self, id: GroupId, space: u64, part: Option<usize>) -> Result<ViewId, String> {
        let Some(g) = self.group(id) else { return Err("This Agent Group is closed.".to_string()) };
        if let Some(v) = self.agent_tab(id, space, part) {
            return Ok(v);
        }
        if self.group_tabs(id).len() >= TABS_MAX {
            return Err(format!("The Agent Group \"{}\" already has {TABS_MAX} Agent Tabs, the most a group can have: close one (close_tab) before opening another.", g.name));
        }
        self.open_agent_tab(id, space, part).ok_or_else(|| format!("There is no Log Space {space}."))
    }

    /// Closes the Agent Tab of View `view` (its group stays, even with no tab).
    // Called by the MCP tools (agent-group-mcp tasks 7, 8.4) and tests.
    #[allow(dead_code)]
    pub fn close_agent_tab(self, view: ViewId) -> Result<(), String> {
        match self.tabs.with_untracked(|v| v.iter().position(|t| !t.is_user() && t.view == view)) {
            Some(i) => {
                self.close_tab(i);
                Ok(())
            }
            None => Err("There is no such Agent Tab: it was closed.".to_string()),
        }
    }

    /// Close group: every Agent Tab of group `id` closes, and the group goes
    /// (its code names nothing from now on). Log Spaces its agent made stay.
    /// If one of its tabs showed, the user's tab that showed before shows again.
    pub fn close_group(self, id: GroupId) {
        let shown_in_group = self.shown_tab().and_then(|i| self.tabs.with_untracked(|v| v.get(i).map(|t| t.group == Some(id)))).unwrap_or(false);
        if shown_in_group {
            // Back to the user's tab it covered (else the user's last tab), not to a sibling.
            let back = self.user_key();
            let to = self.tabs.with_untracked(|v| v.iter().position(|t| t.is_user() && back == Some((t.space, t.part))).or_else(|| v.iter().rposition(|t| t.is_user())));
            match to {
                Some(i) => self.activate_tab(i),
                None => self.activate(None),
            }
        }
        while let Some(i) = self.tabs.with_untracked(|v| v.iter().rposition(|t| t.group == Some(id))) {
            self.close_tab(i);
        }
        self.groups.list.update(|v| v.retain(|g| g.id != id));
    }

    /// Follow agent on group `id` on or off (the chip's menu).
    pub fn set_follow(self, id: GroupId, on: bool) {
        self.change_group(id, |g| g.follow = on);
    }

    /// Folds group `id` into its chip, or shows its Agent Tabs again (a press on the chip).
    pub fn flip_group_open(self, id: GroupId) {
        self.change_group(id, |g| g.open = !g.open);
    }

    /// The user went to another tab themselves: Follow agent turns off in every group.
    pub fn follow_off(self) {
        if self.groups.list.with_untracked(|v| v.iter().any(|g| g.follow)) {
            self.groups.list.update(|v| v.iter_mut().for_each(|g| g.follow = false));
        }
    }

    /// For the MCP layer, after a call of group `id`'s agent changed its
    /// Agent Tab of View `view`: while the group follows, that tab shows
    /// (its group unfolded). Nothing else changes what the user sees.
    // Called by the MCP tools (agent-group-mcp tasks 7, 8.4) and tests.
    #[allow(dead_code)]
    pub fn agent_touched(self, id: GroupId, view: ViewId) {
        let Some(g) = self.group(id) else { return };
        if !g.follow || view.is_user() || !self.tabs.with_untracked(|v| v.iter().any(|t| t.group == Some(id) && t.view == view)) {
            return;
        }
        if !g.open {
            self.change_group(id, |g| g.open = true);
        }
        if self.shown.get_untracked() != view || self.page.with_untracked(|p| p.is_some()) {
            self.show_view(view);
        }
    }

    /// For the MCP layer: a call of group `id`'s agent starts (`true`) or
    /// ends (`false`). The chip shows its busy mark while one is under way
    /// (calls may overlap: they are counted).
    // Called by the MCP tools (agent-group-mcp tasks 7, 8.4) and tests.
    #[allow(dead_code)]
    pub fn group_busy(self, id: GroupId, on: bool) {
        self.change_group(id, |g| g.busy = if on { g.busy + 1 } else { g.busy.saturating_sub(1) });
    }

    /// "Apply to my view" of the Agent Tab of View `view`: its Search, Regex,
    /// Filter, Time Range and columns go to the user's tab of its Log Space
    /// (or File View), opened if there is none, which then shows; the status
    /// bar says so, with Undo. The Agent Tab stays as it is.
    pub fn apply_to_my_view(self, view: ViewId) {
        let Some(t) = self.tabs.with_untracked(|v| v.iter().find(|t| !t.is_user() && t.view == view).copied()) else { return };
        let Some(v) = self.view(view) else { return };
        let k = v.capture();
        let looks = ViewLooks::of_kept(&k);
        let at = (t.space, t.part);
        let before = user_looks(self, at);
        put_user_looks(self, at, looks);
        // Show the user's tab: its kept view (just written) is put back.
        if !(self.shown.get_untracked().is_user() && self.view_key() == Some(at)) {
            self.open_entry(t.space, t.part);
        } else {
            self.page.set(None);
        }
        let name = self.name_of(t.space).unwrap_or_default();
        self.did(format!("Applied the Agent Tab's Filter, Search and columns to your tab {name}"), Undo::Applied { at, before: Box::new(before) });
    }
}

/// Whether the user's view of `at` lives in the window's signals now (its
/// tab shows), not in its Log Space's kept view.
fn user_view_shows(w: Ws, at: (u64, Option<usize>)) -> bool {
    w.shown.get_untracked().is_user() && w.view_key() == Some(at)
}

/// What the user's view of `at` (a Log Space, or a File View of it) holds now.
fn user_looks(w: Ws, at: (u64, Option<usize>)) -> ViewLooks {
    if user_view_shows(w, at) {
        return ViewLooks::of_kept(&ViewState::capture(w));
    }
    let kept = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == at.0).map(|e| e.view_of(at.1))).unwrap_or_default();
    ViewLooks::of_kept(&kept)
}

/// The user's view of `at` takes `looks`: the window's signals while it
/// shows, else the view its Log Space keeps for it (put back when it shows).
pub(crate) fn put_user_looks(w: Ws, at: (u64, Option<usize>), looks: ViewLooks) {
    if user_view_shows(w, at) {
        batch(|| {
            w.query.set(looks.query);
            w.regex.set(looks.regex);
            w.fh.filter.set(looks.filter);
            w.fh.shown.set(looks.filter_columns);
            w.time_from.set(looks.time_from);
            w.time_to.set(looks.time_to);
            w.cols.set(looks.cols);
            w.det_cols.set(looks.det_cols);
        });
        return;
    }
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == at.0) {
            let mut kept = e.view_of(at.1);
            looks.into_kept(&mut kept);
            e.keep_view(at.1, kept);
        }
    });
}
