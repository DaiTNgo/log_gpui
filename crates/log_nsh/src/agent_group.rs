//! Agent Groups (ADR-0025, design `agent-group-mcp` decisions 6 and 10):
//! the table of the groups an agent opened through the MCP Server, each
//! with the code the agent names it by, its name and colour, Follow agent
//! and whether one of its calls is under way; opening and closing their
//! Agent Tabs; Follow agent; "Apply to my view". For the session only:
//! nothing here is written to `spaces.json` (a tab with a group never is).
//!
//! A group's Agent Tabs are the tabs in `Ws::tabs` that carry its key
//! (`TabRef::group`), in tab order: the table does not keep a second list.

use crate::cmd_ctx::{Ctx, acting};
use crate::filter_hl::{ColInfo, Rule, RuleKind, parse_rule};
use crate::hl_template::{SpaceHighlights, Template};
use crate::hl_template_store::{self as templates, HighlightTemplateStore};
use crate::kit::pal;
use crate::saved::{TabRef, ViewState, schedule_save};
use crate::state::{Cols, GroupId, TabView, Undo, ViewId, Ws};
use log_core::filter::FilterState;
use log_core::palette::HighlightColor;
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
    /// What an agent's Command said last (`Ctx::note`): a count, its View
    /// and the text. An MCP call waiting for work that ends later (Next
    /// Error on a big log) answers with it when the work found nothing.
    pub said: Signal<(u64, ViewId, String)>,
    /// The Agent Tabs an MCP call runs on now, once per call (a tab two
    /// calls run on is here twice): their Log Spaces read until the calls
    /// end (`live::Reason::Call`, `live::call`). Not tracked.
    pub called: Signal<Vec<ViewId>>,
    /// Goes up when the Highlight Template library changed
    /// ([`Ws::agent_templates_changed`]): the Agent Tabs that follow a
    /// Template work their rules in force out again ([`TabView::rules_in_force`]).
    pub templates: Signal<u64>,
}

impl Groups {
    pub fn new() -> Self {
        Groups { list: signal(Vec::new()), next: signal(1), said: signal((0, ViewId::USER, String::new())), called: signal(Vec::new()), templates: signal(0) }
    }
}

/// A new group code: 128 random bits, as 32 hex digits.
fn new_code() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| format!("Could not make a group code: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// What "Apply to my view" copies, and its Undo puts back: Search, its
/// Regex, the Filter (with the columns of its panel), its Time Range, the
/// columns, and the whole Highlight state (the Template followed or the own
/// list, and the rules switched off).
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
    pub highlights: SpaceHighlights,
}

impl ViewLooks {
    fn of_kept(v: &ViewState, highlights: SpaceHighlights) -> Self {
        ViewLooks {
            query: v.query.clone(),
            regex: v.regex,
            filter: v.filter.clone(),
            filter_columns: v.filter_columns.clone(),
            time_from: v.time_from.clone(),
            time_to: v.time_to.clone(),
            cols: v.cols.clone(),
            det_cols: v.det_cols.clone(),
            highlights,
        }
    }

    /// Puts the view part into `v`; the Highlight state is given back, for the Log Space's entry.
    fn into_kept(self, v: &mut ViewState) -> SpaceHighlights {
        v.query = self.query;
        v.regex = self.regex;
        v.filter = self.filter;
        v.filter_columns = self.filter_columns;
        v.time_from = self.time_from;
        v.time_to = self.time_to;
        v.cols = self.cols;
        v.det_cols = self.det_cols;
        self.highlights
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
pub fn group_color(i: usize) -> u32 {
    group_colors()[i % GROUPS_MAX]
}

impl Ws {
    /// Opens an Agent Group named `name` ("Agent" when None or blank): its
    /// key and code. Refused while [`GROUPS_MAX`] are open.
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
    pub fn group_busy(self, id: GroupId, on: bool) {
        self.change_group(id, |g| g.busy = if on { g.busy + 1 } else { g.busy.saturating_sub(1) });
    }

    /// "Apply to my view" of the Agent Tab of View `view`: its Search, Regex,
    /// Filter, Time Range, columns and Highlight state (the Template it
    /// follows or its own list, with the rules switched off) go to the
    /// user's tab of its Log Space (or File View), opened if there is none,
    /// which then shows; the status bar says so, with one Undo for all of
    /// it. The Agent Tab stays as it is.
    pub fn apply_to_my_view(self, view: ViewId) {
        let Some(t) = self.tabs.with_untracked(|v| v.iter().find(|t| !t.is_user() && t.view == view).copied()) else { return };
        let Some(v) = self.view(view) else { return };
        let k = v.capture();
        let looks = ViewLooks::of_kept(&k, v.highlights.map(|h| h.get_untracked()).unwrap_or_default());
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
        self.did(format!("Applied the Agent Tab's Filter, Search, columns and Highlights to your tab {name}"), Undo::Applied { at, before: Box::new(before) });
    }
}

/// Whether the user's view of `at` lives in the window's signals now (its
/// tab shows), not in its Log Space's kept view.
fn user_view_shows(w: Ws, at: (u64, Option<usize>)) -> bool {
    w.shown.get_untracked().is_user() && w.view_key() == Some(at)
}

/// What the user's view of `at` (a Log Space, or a File View of it) holds now.
fn user_looks(w: Ws, at: (u64, Option<usize>)) -> ViewLooks {
    let highlights = entry_highlights(w, at.0).unwrap_or_default();
    if user_view_shows(w, at) {
        return ViewLooks::of_kept(&ViewState::capture(w), highlights);
    }
    let kept = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == at.0).map(|e| e.view_of(at.1))).unwrap_or_default();
    ViewLooks::of_kept(&kept, highlights)
}

/// The user's view of `at` takes `looks`: the window's signals while it
/// shows, else the view its Log Space keeps for it (put back when it shows).
pub(crate) fn put_user_looks(w: Ws, at: (u64, Option<usize>), looks: ViewLooks) {
    if user_view_shows(w, at) {
        batch(|| {
            // The Highlight state is the Log Space's (its entry); the window's list follows.
            put_entry_highlights(w, at.0, looks.highlights.clone());
            sync_window_rules(w);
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
            e.highlights = looks.into_kept(&mut kept);
            e.keep_view(at.1, kept);
        }
    });
    schedule_save(w);
}

// ----- Highlight Rules of the user's tab and of Agent Tabs ---------------------
//
// Spec `highlight-rule` ("Highlight Rule của Agent Tab"), openspec
// `per-space-highlight-templates` section 7. The user's View keeps its
// Highlight state in its Log Space (`SpaceEntry::highlights`); an Agent Tab
// keeps its own in `TabView::highlights`, copied from the user's when it
// opened. The `highlight.*` tools change one or the other, never a Template.

/// What Log Space `space` keeps as its Highlight state (None: no such Log Space).
fn entry_highlights(w: Ws, space: u64) -> Option<SpaceHighlights> {
    w.spaces.with_untracked(|v| v.iter().find(|e| e.id == space).map(|e| e.highlights.clone()))
}

/// Log Space `space` keeps `h` (saved with it). Nothing when it holds `h` already.
fn put_entry_highlights(w: Ws, space: u64, h: SpaceHighlights) {
    if w.spaces.with_untracked(|v| v.iter().find(|e| e.id == space).is_none_or(|e| e.highlights == h)) {
        return;
    }
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == space) {
            e.highlights = h;
        }
    });
    schedule_save(w);
}

/// The window's list of rules (`w.fh.rules`, what the Highlights panel lists
/// and the window's View paints with) is the one in force for the View that
/// shows: the user's Log Space's, or the Agent Tab's own. Called when an
/// Agent Tab shows and after a change to the state of the View that shows.
pub fn sync_window_rules(w: Ws) {
    let Some(h) = w.highlights_of(w.shown.get_untracked()) else { return };
    let rules = templates::with(|s| h.effective_now(s));
    if w.fh.rules.with_untracked(|r| *r != rules) {
        w.fh.rules.set(rules);
    }
}

/// Undo of a `highlight.*` call (`Undo::ViewHighlights`).
pub fn put_highlights_back(w: Ws, view: ViewId, space: u64, before: SpaceHighlights) {
    w.fh.cancel_edit();
    w.fh.recolor.set(None);
    if view.is_user() {
        put_entry_highlights(w, space, before);
    } else if let Some(sig) = w.view(view).and_then(|v| v.highlights) {
        sig.set(before);
    }
    sync_window_rules(w);
}

/// A new Agent Tab's View `v` on Log Space `space` starts with the user's
/// Log Space's Highlight state: the same Template or own list, the same
/// rules switched off. (Called by `Ws::open_agent_tab`.)
pub fn start_agent_highlights(w: Ws, v: TabView, space: u64) {
    if let (Some(sig), Some(h)) = (v.highlights, entry_highlights(w, space)) {
        sig.set(h);
    }
}

impl TabView {
    /// The Highlight Rules this View paints with, as the panel lists them:
    /// the user's View the window's (`w.fh.rules`, the user's Log Space's in
    /// force), an Agent Tab its own state's. Tracked: it also follows a
    /// Template library change and the Theme.
    pub fn rules_in_force(&self, w: Ws) -> Vec<Rule> {
        match self.highlights {
            None => w.fh.rules.get(),
            Some(h) => {
                let _ = (w.groups.templates.get(), w.theme.generation.get());
                h.with(|h| templates::with(|s| h.effective_now(s)))
            }
        }
    }
}

impl Ws {
    /// The Log Space the user's tab is on, also while an Agent Tab covers it.
    pub fn user_space(self) -> Option<u64> {
        let key = if self.shown.get_untracked().is_user() { self.view_key() } else { self.user_key() };
        key.map(|k| k.0)
    }

    /// The Highlight state of View `view` now: the user's (its Log Space's)
    /// or an Agent Tab's. None: no Log Space shows in the user's tab, or the
    /// Agent Tab is closed. Not tracked.
    pub fn highlights_of(self, view: ViewId) -> Option<SpaceHighlights> {
        if view.is_user() {
            return entry_highlights(self, self.user_space()?);
        }
        self.view(view)?.highlights.map(|h| h.get_untracked())
    }

    /// View `view`'s Highlight state becomes `h` (no Undo step, no status
    /// note: the caller says them), and the window's list follows when `view`
    /// shows. Why not, when there is no such state ([`Ws::highlights_of`]).
    pub fn set_highlights_of(self, view: ViewId, h: SpaceHighlights) -> Result<(), String> {
        if view.is_user() {
            let space = self.user_space().ok_or_else(no_user_log)?;
            put_entry_highlights(self, space, h);
        } else {
            let sig = self.view(view).and_then(|v| v.highlights).ok_or_else(|| format!("there is no Agent Tab with view {} now (it was closed)", view.0))?;
            sig.set(h);
        }
        sync_window_rules(self);
        Ok(())
    }

    /// The Template library changed (an event of `hl_template_store`):
    /// Agent Tabs following a Template work their rules out again. `deleted`
    /// is the Template just deleted (`ChangeKind::Deleted`): an Agent Tab
    /// that followed it keeps its rules as its own list.
    pub fn agent_templates_changed(self, deleted: Option<&Template>) {
        if let Some(t) = deleted {
            for v in self.views.with_untracked(|v| v.clone()) {
                if let Some(h) = v.highlights {
                    h.update(|h| {
                        h.on_template_deleted(t);
                    });
                }
            }
        }
        self.groups.templates.update(|n| *n += 1);
        sync_window_rules(self);
    }
}

fn no_user_log() -> String {
    "no Log Space shows in the user's tab, so it has no Highlight Rules".to_string()
}

/// What an agent's `highlight.*` call changes: the Highlight state of its
/// View (`cx.view`: an Agent Tab's, or the user's Log Space's), never a
/// Template. `f` changes a copy; when that differs the View takes it, in the
/// user's tab with a status note and one Undo, in an Agent Tab with neither
/// (spec `agent-group`: a change inside an Agent Tab says nothing).
fn change_highlights<R>(cx: &Ctx, toast: &str, f: impl FnOnce(&HighlightTemplateStore, &mut SpaceHighlights) -> Result<R, String>) -> Result<R, String> {
    let w = cx.w;
    let mut h = w.highlights_of(cx.view).ok_or_else(no_user_log)?;
    let before = h.clone();
    let out = templates::with(|s| f(s, &mut h))?;
    if h != before {
        let space = w.user_space();
        w.set_highlights_of(cx.view, h)?;
        if cx.view.is_user() {
            if let Some(space) = space {
                acting(cx.actor.as_deref(), || w.did(toast.to_string(), Undo::ViewHighlights { view: cx.view, space, before: Box::new(before) }));
            }
        }
    }
    Ok(out)
}

/// Whether the View of `cx` has Highlight Rule `id`.
pub fn has_rule(cx: &Ctx, id: u64) -> bool {
    cx.w.highlights_of(cx.view).is_some_and(|h| templates::with(|s| h.rules(s).iter().any(|r| r.id == id)))
}

/// Highlight Rule `id` of the View of `cx`, as in force (with its switch).
pub fn rule_of(cx: &Ctx, id: u64) -> Option<Rule> {
    let h = cx.w.highlights_of(cx.view)?;
    templates::with(|s| h.effective_now(s)).into_iter().find(|r| r.id == id)
}

/// `highlight.add_rule`: the condition `typed` (read against `cols`) in
/// `color` (None: New rule's, which then moves to the next) at the end of the
/// list of the View of `cx`. A View following a Template leaves it (it is
/// then its own list, ●). The rule's id (unique app-wide).
pub fn add_rule(cx: &Ctx, typed: &str, color: Option<u32>, cols: &[ColInfo]) -> Result<u64, String> {
    let w = cx.w;
    let chosen = color.unwrap_or_else(|| w.fh.new_color.get_untracked());
    // Outside the library's lock (`with` below): the counter is the library's.
    // Read first, so a condition that does not read uses up no id.
    parse_rule(1, typed, chosen, cols)?;
    let id = templates::next_rule_id();
    let rule = parse_rule(id, typed, chosen, cols)?;
    change_highlights(cx, "Added a Highlight Rule", |s, h| {
        h.edit(s, pal::tone(), |v| v.push(rule));
        Ok(())
    })?;
    if color.is_none() {
        // The next rule gets the next color.
        let colors = crate::filter_hl::rule_colors();
        let at = colors.iter().position(|c| *c == chosen).unwrap_or(0);
        w.fh.new_color.set(colors[(at + 1) % colors.len()]);
    }
    Ok(id)
}

/// `highlight.edit_rule`: rule `id` takes the condition `typed`, the color
/// `color` and the switch `on` (each if given); it keeps its place. One
/// Undo step. The switch is the View's and never leaves a Template.
pub fn edit_rule(cx: &Ctx, id: u64, typed: Option<&str>, color: Option<u32>, on: Option<bool>, cols: &[ColInfo]) -> Result<(), String> {
    change_highlights(cx, "Edited the Highlight Rule", |s, h| {
        let tone = pal::tone();
        let old = h.effective(s, tone).into_iter().find(|r| r.id == id).ok_or_else(|| format!("there is no Highlight Rule {id}"))?;
        let parsed = typed.map(|t| parse_rule(id, t, color.unwrap_or(old.color), cols)).transpose()?;
        if parsed.is_some() || color.is_some() {
            h.edit(s, tone, |v| {
                let Some(r) = v.iter_mut().find(|r| r.id == id) else { return };
                if let Some(mut p) = parsed {
                    p.on = r.on;
                    *r = p;
                } else if let Some(c) = color {
                    r.color = c;
                    if let RuleKind::Column(hc) = &mut r.kind {
                        hc.color = HighlightColor::Custom(log_core::palette::format_hex(c));
                    }
                }
            });
        }
        if let Some(on) = on {
            h.set_on(id, on);
        }
        Ok(())
    })
}

/// `highlight.remove_rule`: rule `id` leaves the list of the View of `cx` (one Undo step).
pub fn remove_rule(cx: &Ctx, id: u64) -> Result<(), String> {
    change_highlights(cx, "Removed the Highlight Rule", |s, h| {
        if !h.rules(s).iter().any(|r| r.id == id) {
            return Err(format!("there is no Highlight Rule {id}"));
        }
        h.edit_hl(s, |v| v.retain(|r| r.id != id));
        Ok(())
    })
}
