//! The Command Palette (⌘K, or the ⌘K button of the title bar), over the
//! workspace: one field, the commands that work in the tab shown, each with
//! its shortcut on the right.
//!
//! An empty field lists the five commands run last ("Recently used", kept
//! across restarts), then the others. Typing keeps the commands whose name has
//! every typed word in it, anywhere and in any case (not letters picked one by
//! one), ranked by where the first word lands, the typed words in bold accent.
//! A setting whose name matches shows under "Settings" and opens the Settings
//! tab at it (`Palette::jump` says where: the Settings page reads it). When no
//! command matches, "Search settings for …" does the same with the words.
//! ↑ ↓ pick a row, Enter or a press runs it, Esc or the backdrop closes.
//!
//! The commands are a registry ([`Command`]): [`builtin`] lists those of the
//! workspace, and any part of the UI adds its own with [`Palette::add`]. A
//! command's shortcut is bound by the registry too ([`palette_keys`]), so the
//! key and the row the palette shows never disagree. A command tied to a
//! `log_core::keymap::Command` takes its shortcut from the user's
//! `keymap.json`, and says "Changed" when it is not the default.

use crate::cmd_args::{Arg, ArgKind};
use crate::cmd_ctx::{self, Ctx, NO_LOG};
use crate::file::{ERROR_MARK, GoTo, clock, fmt_clock, parse_go_to};
use crate::kit::*;
use crate::mcp::Level;
use serde_json::{Value, json};
use crate::marks::FpTab;
use crate::picker::{Platform, config_dir};
use crate::state::*;
use log_core::keymap::{self, Keymap};
use nsh_core::element::input;
use nsh_core::keymap::{Keystroke, When};
use nsh_core::prelude::*;
use std::rc::Rc;

/// The most commands "Recently used" lists.
pub const MAX_RECENT: usize = 5;

/// What a Command does when it runs: on a [`Ctx`] (the window, the View it
/// acts on, its `args`), giving what it did (`Null`: nothing to say) or why
/// it could not.
pub type Run = Rc<dyn Fn(&Ctx) -> Result<Value, String>>;

/// What a Command acts on, so it is known where it can run (see [`Here::allows`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The View of its [`Ctx`] (or what every View shares: a setting, a
    /// Log Space's Bookmarks, a dock of the window): runs on an Agent Tab
    /// in the background too.
    View,
    /// What only the View shown has (its panels, the Bottom View, a field,
    /// a picker, the tab bar's tab): runs only on the View shown.
    Window,
}

/// Something the palette runs. `group` and `title` make the row's name
/// ("Group: Title", the group fainter). It owns its names and its action, so a
/// command made at run time (a Terminal Command's) carries what it runs.
#[derive(Clone)]
pub struct Command {
    /// Never changes: Recently used and the Keymap page know it by this.
    pub id: SharedString,
    pub group: SharedString,
    pub title: SharedString,
    /// Its shortcut as nsh writes keystrokes (`mod+alt+b`, `ctrl+g`), or "".
    /// Ignored when `keymap` is set: the Keymap gives it.
    pub key: SharedString,
    /// The Keymap's command for it, when log_core's Keymap has one.
    pub keymap: Option<keymap::Command>,
    /// Works only on a Log Space's tab (hidden on Settings, a Device, a Log Format).
    pub log_only: bool,
    /// A command that switches something on and off: whether it is on now (the row says On or Off).
    pub on: Option<fn(Ws) -> bool>,
    /// What it takes instead of asking (MCP's `run_command`; `list_commands`
    /// shows them as a JSON schema, `cmd_args::schema`).
    pub args: &'static [Arg],
    /// Run from a Shortcut, it asks: opens a dialog, a picker or a field
    /// to type in. Such a Command must take `args` (a test sees to it).
    pub asks: bool,
    /// What it needs turned on to run over MCP (Settings › Agents).
    pub needs: Level,
    /// Listed in the Command Palette (false: only for agents, it means
    /// nothing without `args`).
    pub palette: bool,
    /// The argument that names the Device it acts on (`device`), when it
    /// acts on one: the MCP layer gives its value to `mcp::gate` with
    /// `needs` (Allow devices, and that Device's "Agents may use this
    /// Device" box).
    pub device_arg: Option<&'static str>,
    pub scope: Scope,
    pub run: Run,
}

/// Commands compare by id (the registry is a signal).
impl PartialEq for Command {
    fn eq(&self, o: &Self) -> bool {
        self.id == o.id
    }
}

/// `run` acts on the window: only on the View shown.
fn on_window(run: impl Fn(Ws) + 'static) -> Run {
    Rc::new(move |cx: &Ctx| -> Result<Value, String> {
        run(cx.window()?);
        Ok(Value::Null)
    })
}

impl Command {
    /// A Command with no shortcut, listed on every tab, not an on/off one,
    /// no `args`, needing Allow control over MCP: set the other fields with
    /// `Command { .., ..Command::view(..) }`.
    pub fn view(id: impl Into<SharedString>, group: impl Into<SharedString>, title: impl Into<SharedString>, run: impl Fn(&Ctx) -> Result<Value, String> + 'static) -> Self {
        Command {
            id: id.into(),
            group: group.into(),
            title: title.into(),
            key: SharedString::default(),
            keymap: None,
            log_only: false,
            on: None,
            args: &[],
            asks: false,
            needs: Level::Control,
            palette: true,
            device_arg: None,
            scope: Scope::View,
            run: Rc::new(run),
        }
    }

    /// A Command on the window ([`Scope::Window`]): only on the View shown.
    pub fn window(id: impl Into<SharedString>, group: impl Into<SharedString>, title: impl Into<SharedString>, run: impl Fn(Ws) + 'static) -> Self {
        Command { scope: Scope::Window, run: on_window(run), ..Command::view(id, group, title, |_| Ok(Value::Null)) }
    }

    /// A Command on what every View shares (a setting): runs whatever the
    /// View of its [`Ctx`].
    pub fn shared(id: impl Into<SharedString>, group: impl Into<SharedString>, title: impl Into<SharedString>, run: impl Fn(Ws) + 'static) -> Self {
        Command::view(id, group, title, move |cx: &Ctx| -> Result<Value, String> {
            run(cx.w);
            Ok(Value::Null)
        })
    }

    pub fn name(&self) -> String {
        format!("{}: {}", self.group, self.title)
    }

    /// Runs it on `cx`. The caller checked where (`available`) and, over
    /// MCP, the `args` (`cmd_args::check`).
    pub fn call(&self, cx: &Ctx) -> Result<Value, String> {
        (self.run)(cx)
    }
}

/// Every Command of `cmds` that asks but takes no `args` (an agent could not
/// run it without the dialog): their ids. Kept empty (task 4.8's test,
/// `tests/command_args.rs`, over the whole registry).
pub fn asking_without_args(cmds: &[Command]) -> Vec<String> {
    cmds.iter().filter(|c| c.asks && c.args.is_empty()).map(|c| c.id.to_string()).collect()
}

/// A setting the palette can find by name: where it lives in Settings.
#[derive(Clone, Copy)]
pub struct Setting {
    /// The key the Settings page knows it by (see [`SettingsJump`]).
    pub key: &'static str,
    pub label: &'static str,
    /// The Settings page it is on.
    pub page: &'static str,
}

/// The settings of the design's Settings tab, by page.
pub const SETTINGS: &[Setting] = &[
    Setting { key: "theme", label: "Theme", page: "Appearance" },
    Setting { key: "perfMonitor", label: "Performance Monitor", page: "Appearance" },
    Setting { key: "searchHighlight", label: "Search Highlight", page: "Log view" },
    Setting { key: "syntaxColor", label: "Syntax Color", page: "Log view" },
    Setting { key: "valueColors", label: "Value Colors", page: "Log view" },
    Setting { key: "sourceCol", label: "Source Column", page: "Log view" },
    Setting { key: "density", label: "Density", page: "Log view" },
    Setting { key: "timeGap", label: "Time Gap", page: "Log view" },
    Setting { key: "liveWindow", label: "Live Window", page: "Live & remote" },
    Setting { key: "loadMore", label: "Load More Step", page: "Live & remote" },
    Setting { key: "fullRead", label: "Full Read Limit", page: "Live & remote" },
    Setting { key: "globFiles", label: "Files per Live Glob", page: "Live & remote" },
    Setting { key: "globScan", label: "Look for new files every", page: "Live & remote" },
    Setting { key: "filesFollow", label: "Follow from Files", page: "Live & remote" },
    Setting { key: "xferAtOnce", label: "Files copied at once", page: "Live & remote" },
    Setting { key: "warmBudget", label: "Warm Tab Budget", page: "Memory" },
    Setting { key: "indexCache", label: "Index Cache", page: "Memory" },
    Setting { key: "indexCacheLimit", label: "Index Cache Limit", page: "Memory" },
    Setting { key: "mcpServer", label: "MCP Server", page: "Agents" },
    Setting { key: "mcpControl", label: "Allow control", page: "Agents" },
    Setting { key: "mcpDevices", label: "Allow devices", page: "Agents" },
    Setting { key: "mcpPort", label: "Port", page: "Agents" },
];

/// Where the Settings tab should go when the palette opens it. The Settings
/// page reads [`Palette::jump`], goes there, and sets it back to `None`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SettingsJump {
    /// Show this setting (a [`Setting::key`]).
    Setting(&'static str),
    /// Fill "Search settings" with this text.
    Search(String),
    /// The Keymap page, with this command's row waiting for a new shortcut.
    Rebind(SharedString),
}

/// The palette's state: one field of [`Ws`].
#[derive(Clone, Copy)]
pub struct Palette {
    pub open: Signal<bool>,
    pub q: Signal<String>,
    /// The picked row, among the commands and settings listed.
    pub sel: Signal<usize>,
    /// Ids of the commands run last, newest first.
    pub recent: Signal<Vec<String>>,
    /// Every command, in the order "All commands" lists them.
    pub commands: Signal<Vec<Command>>,
    pub keymap: Signal<Keymap>,
    /// The hook of the Settings page: where it should go (see [`SettingsJump`]).
    pub jump: Signal<Option<SettingsJump>>,
    pub field: ElementRef,
}

impl Palette {
    pub fn new() -> Self {
        Palette {
            open: signal(false),
            q: signal(String::new()),
            sel: signal(0),
            recent: signal(load_recent()),
            commands: signal(builtin()),
            keymap: signal(Keymap::load(&config_dir().join("keymap.json")).unwrap_or_default()),
            jump: signal(None),
            field: element_ref(),
        }
    }

    /// Adds `c` to the registry (its shortcut is bound at once); one with the same id is replaced.
    pub fn add(self, c: Command) {
        self.commands.update(|v| match v.iter().position(|x| x.id == c.id) {
            Some(i) => v[i] = c,
            None => v.push(c),
        });
    }

    /// The shortcut of `c` now, as nsh writes keystrokes, and whether the user changed it.
    pub fn key_of(self, c: &Command) -> (String, bool) {
        match c.keymap {
            Some(k) => self.keymap.with(|m| (m.shortcuts(k).first().map(stroke_of).unwrap_or_default(), !m.is_default(k))),
            None => (c.key.to_string(), false),
        }
    }
}

// ----- the registry ---------------------------------------------------------

/// Commands the palette lists only on a Live Log Space's tab (a Static one has no Breaks).
const LIVE_ONLY: &[&str] = &["navigate.next_break", "navigate.prev_break"];

/// The workspace's own commands.
pub fn builtin() -> Vec<Command> {
    use crate::view_cmds as vc;
    use keymap::Command as K;
    // What only the View shown has (the tab bar's tabs): only there.
    let win = |id: &'static str, title: &'static str, keymap: Option<K>, run: fn(Ws)| Command { keymap, log_only: true, ..Command::window(id, "Workspace", title, run) };
    // What every View shares (the window's docks, a page of its own): whatever the View.
    let all = |id: &'static str, group: &'static str, title: &'static str, keymap: Option<K>, on: Option<fn(Ws) -> bool>, run: fn(Ws)| Command { keymap, on, ..Command::shared(id, group, title, run) };
    // Navigate: on the View of the run, shown or not.
    let nav = |id: &'static str, title: &'static str, keymap: Option<K>, run: fn(&Ctx) -> Result<Value, String>| Command { keymap, log_only: true, ..Command::view(id, "Navigate", title, run) };
    let mut out = vec![
        // Opens files as a new Log Space (`paths`); without, the Open picker.
        Command { keymap: Some(K::NewLogSpace), asks: true, args: crate::space_cmds::OPEN_ARGS, ..Command::view("workspace.open", "Workspace", "Open Files…", crate::space_cmds::open_files) },
        all("workspace.open_settings", "Workspace", "Settings", Some(K::OpenSettings), None, |w| w.show_page(Page::Settings)),
        all("workspace.open_keymap", "Workspace", "Keymap", Some(K::OpenKeymap), None, |w| {
            w.palette.jump.set(Some(SettingsJump::Search("Keymap".into())));
            w.show_page(Page::Settings)
        }),
        Command { keymap: Some(K::CloseTab), log_only: true, ..Command::view("workspace.close_tab", "Workspace", "Close Tab", close_tab) },
        win("workspace.close_other_tabs", "Close Other Tabs", Some(K::CloseOtherTabs), |w| {
            if let Some(i) = w.shown_tab() {
                w.close_other_tabs(i)
            }
        }),
        win("workspace.close_all_tabs", "Close All Tabs", None, |w| w.close_all_tabs()),
        // Compare: two Runs of a Log Space side by side. New… asks (the picker) unless it is given arguments.
        Command { asks: true, args: crate::compare::cmds::NEW_ARGS, ..Command::view("compare.new", "Compare", "New…", crate::compare::cmds::new) },
        Command::view("compare.next", "Compare", "Next Difference", crate::compare::cmds::next),
        Command::view("compare.previous", "Compare", "Previous Difference", crate::compare::cmds::previous),
        // The Log Space of the View (or whose File View it is): no question, Undo instead.
        Command { log_only: true, ..Command::view("workspace.remove_log_space", "Workspace", "Remove Log Space", remove_log_space) },
        all("dock.log_spaces", "Dock", "Log Spaces", None, Some(|w| w.left.get() == Some(LeftPanel::Spaces)), |w| toggle_left(w, LeftPanel::Spaces)),
        all("dock.devices", "Dock", "Devices", None, Some(|w| w.left.get() == Some(LeftPanel::Devices)), |w| toggle_left(w, LeftPanel::Devices)),
        all("dock.commands", "Dock", "Commands", None, Some(|w| w.left.get() == Some(LeftPanel::Commands)), |w| toggle_left(w, LeftPanel::Commands)),
        all("sidebar.toggle_right", "Dock", "Right Sidebar", Some(K::ToggleContextSidebar), Some(|w| w.side.get()), |w| w.side.set(!w.side.get())),
        // The window's right dock: only where it shows.
        Command { key: "mod+alt+1".into(), log_only: true, ..Command::window("panel.filter", "Panel", "Filter", |w| show_panel(w, Panel::Filter)) },
        Command { key: "mod+alt+2".into(), log_only: true, ..Command::window("panel.columns", "Panel", "Columns", |w| show_panel(w, Panel::Columns)) },
        Command { key: "mod+alt+3".into(), log_only: true, ..Command::window("panel.highlights", "Panel", "Highlights", |w| show_panel(w, Panel::Highlights)) },
        // Search, Filter, Columns with `args` (agent-group-mcp 5.1–5.3): on the View of the run, shown or not.
        vc::both("search.clear", "Search", "Clear", &[], vc::clear_search),
        vc::agent("search.set_regex", "Search", "Set Regex", vc::SET_REGEX, vc::set_regex),
        vc::agent("filter.set", "Filter", "Set Values", vc::FILTER_SET, vc::set_filter),
        vc::agent("filter.set_custom", "Filter", "Set Custom Value", vc::FILTER_CUSTOM, vc::set_custom),
        vc::agent("filter.clear_column", "Filter", "Clear Column", vc::FILTER_COLUMN, vc::clear_column),
        vc::agent("filter.set_time_range", "Filter", "Set Time Range", vc::TIME_RANGE, vc::set_time_range),
        vc::both("filter.clear_time_range", "Filter", "Clear Time Range", &[], vc::clear_time_range),
        Command { on: Some(vc::filter_paused), ..vc::both("filter.pause", "Filter", "Pause / Resume", vc::PAUSE, vc::pause_filter) },
        vc::both("filter.clear_all", "Filter", "Clear All", &[], vc::clear_filter),
        vc::agent("columns.hide", "Columns", "Hide", vc::COLUMN_ARGS, vc::hide_column),
        vc::agent("columns.show", "Columns", "Show", vc::COLUMN_ARGS, vc::show_column),
        vc::both("columns.show_all", "Columns", "Show All", &[], vc::show_all_columns),
        // Every column back to Auto-fit (column-resize): on the View shown.
        Command { log_only: true, ..Command::window("columns.auto_fit_all", "Columns", "Auto-fit All", crate::col_resize::auto_fit_all) },
        Command { key: "ctrl+g".into(), asks: true, args: GO_TO_TIME_ARGS, ..nav("navigate.go_to_time", "Go to Time…", None, go_to_time) },
        nav("navigate.next_error", "Next Error", Some(K::GoNextError), |cx| jump_error(cx, true)),
        nav("navigate.prev_error", "Previous Error", Some(K::GoPrevError), |cx| jump_error(cx, false)),
        nav("navigate.next_bookmark", "Next Bookmark", Some(K::GoNextBookmark), |cx| crate::view_nav::jump_bookmark(cx, true)),
        nav("navigate.prev_bookmark", "Previous Bookmark", Some(K::GoPrevBookmark), |cx| crate::view_nav::jump_bookmark(cx, false)),
        // Listed only on a Live Log Space's tab (see LIVE_ONLY).
        nav("navigate.next_break", "Next Break", Some(K::GoNextBreak), |cx| crate::view_nav::jump_break(cx, true)),
        nav("navigate.prev_break", "Previous Break", Some(K::GoPrevBreak), |cx| crate::view_nav::jump_break(cx, false)),
        // Rows and Level Markers (agent-group-mcp 5.4, 5.6).
        vc::agent("navigate.go_to_row", "Navigate", "Go to Row", vc::GO_TO_ROW, vc::go_to_row),
        vc::agent("navigate.select_rows", "Navigate", "Select Rows", vc::SELECT_ROWS, vc::select_rows),
        nav("navigate.next_warning", "Next Warning", Some(K::GoNextWarning), |cx| vc::jump_warning(cx, true)),
        nav("navigate.prev_warning", "Previous Warning", Some(K::GoPrevWarning), |cx| vc::jump_warning(cx, false)),
        // The Bottom View is the window's (`bottom::install` puts in the one that also hides it).
        Command { keymap: Some(K::ToggleInspector), log_only: true, on: Some(|w| crate::bottom::in_sight(w, FpTab::Inspector)), ..Command::window("inspector.toggle", "Inspector", "Show / Hide", |w| crate::bottom::open_on(w, FpTab::Inspector)) },
        // Bookmarks, Markers, Highlight Rules, Focus Tabs with `args` (agent-group-mcp 5.5–5.7).
        vc::agent("bookmark.create", "Bookmark", "Create", vc::CREATE, vc::create_bookmark),
        vc::agent("bookmark.add_rows", "Bookmark", "Add Rows", vc::ADD_ROWS, vc::add_rows),
        vc::agent("bookmark.rename_list", "Bookmark", "Rename List", vc::RENAME_LIST, vc::rename_list),
        vc::agent("bookmark.close_list", "Bookmark", "Close List", vc::LIST_ARGS, vc::close_list),
        vc::agent("bookmark.switch_list", "Bookmark", "Switch List", vc::LIST_ARGS, vc::switch_list),
        vc::agent("marker.paint", "Marker", "Paint", vc::PAINT, vc::paint_marker),
        vc::agent("marker.remove", "Marker", "Remove", vc::UNPAINT, vc::remove_marker),
        // The Project's rules: from any tab.
        Command { log_only: false, ..vc::agent("highlight.add_rule", "Highlight", "Add Rule", vc::ADD_RULE, vc::add_rule) },
        Command { log_only: false, ..vc::agent("highlight.edit_rule", "Highlight", "Edit Rule", vc::EDIT_RULE, vc::edit_rule) },
        Command { log_only: false, ..vc::agent("highlight.remove_rule", "Highlight", "Remove Rule", vc::REMOVE_RULE, vc::remove_rule) },
        vc::agent("focus_tab.open", "Focus Tab", "Open", vc::OPEN_TAB, vc::open_focus_tab),
        vc::agent("focus_tab.close", "Focus Tab", "Close", vc::CLOSE_TAB, vc::close_focus_tab),
        vc::agent("focus_tab.switch", "Focus Tab", "Switch", vc::SWITCH_TAB, vc::switch_focus_tab),
        Command { keymap: Some(K::CommandPalette), ..Command::window("command_palette.toggle", "Workspace", "Command Palette", toggle) },
        // A setting (`name`); without, the list of themes.
        Command { asks: true, args: crate::theme_ui::SELECT_ARGS, ..Command::view("theme.select", "Theme", "Select…", crate::theme_ui::select) },
    ];
    // Log Space: rename, add and remove files, Log Format, read again (task 5.8).
    out.extend(crate::space_cmds::commands());
    // Settings: a setting by key, a Shortcut (task 5.9).
    out.extend(crate::settings_cmds::commands());
    out
}

/// Close Tab: the tab of the View of `cx`, an Agent Tab's (shown or not)
/// or the user's tab shown.
fn close_tab(cx: &Ctx) -> Result<Value, String> {
    if !cx.view.is_user() {
        cx.w.close_agent_tab(cx.view)?;
        return Ok(Value::Null);
    }
    // The user's tab: only while it shows (an Agent Tab may show instead).
    cx.tab_view()?;
    if let Some(i) = cx.w.shown_tab() {
        cx.w.close_tab(i)
    }
    Ok(Value::Null)
}

/// Remove Log Space: the one the View of `cx` shows (or whose file it
/// shows alone); no question, the status bar offers Undo.
fn remove_log_space(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let id = v.file.with_untracked(|f| f.as_ref().map(|f| f.id)).ok_or(NO_LOG)?;
    let name = cx.w.name_of(id).unwrap_or_default();
    cx.w.remove_space(id);
    Ok(json!({ "removed": id, "name": name }))
}

fn toggle_left(w: Ws, p: LeftPanel) {
    w.left.set(if w.left.get() == Some(p) { None } else { Some(p) });
}

/// Shows the right dock at panel `p` (a Log Space's tab, where the panels are).
pub(crate) fn show_panel(w: Ws, p: Panel) {
    w.page.set(None);
    w.panel.set(p);
    w.side.set(true);
}

/// What Go to Time takes instead of its field.
const GO_TO_TIME_ARGS: &[Arg] = &[Arg::required("time", ArgKind::Time, "A time of the log, as the Go to Time field takes it: 10:42, 10:42:07, 2026-12-08 10:42, or -15m back from the newest line.")];

/// Go to Time: selects the first line at or after `time` (never narrows).
/// Without it (a Shortcut, the Command Palette) the field takes the
/// keyboard; its Enter calls this again with what was typed. On screen, the
/// field empties and the status bar says where it went, with Undo.
pub fn go_to_time(cx: &Ctx) -> Result<Value, String> {
    let Some(typed) = cx.text("time").map(|t| t.trim().to_string()) else {
        let w = cx.window()?;
        // After the palette's field lets the focus go.
        let field = w.gt_field;
        set_timeout(std::time::Duration::from_millis(30), move || field.focus());
        return Ok(Value::Null);
    };
    let v = cx.tab_view()?;
    let sp = v.file.get_untracked().ok_or(NO_LOG)?;
    let span = sp.space.stats.first_ms.zip(sp.space.stats.last_ms);
    let target = match parse_go_to(&typed, span.map(|(_, last)| last)) {
        GoTo::At(t) if span.is_some_and(|(a, b)| t >= a && t <= b) => t,
        GoTo::At(_) => {
            return Err(match span {
                Some((a, b)) => format!("{typed} is outside this view: it spans {} – {}", fmt_clock(a), fmt_clock(b)),
                None => "this view has no times".to_string(),
            });
        }
        GoTo::Bad => return Err(format!("\"{typed}\" is not a time: try 10:42, 10:42:07, 2026-12-08 10:42 or -15m")),
        GoTo::Empty => return Err("missing `time`".to_string()),
    };
    let f = sp.space.clone();
    let cx = cx.clone();
    v.owner.run(|| {
        spawn(async move {
            let f2 = f.clone();
            let Ok(Some((n, ts))) = blocking(move || f.first_at_or_after(target)).await else { return };
            let prev = v.selected.get_untracked();
            cx.show_line(n);
            let Ok(w) = cx.window() else { return };
            // The field empties when it held this time (it is the user's).
            if w.gt_q.with_untracked(|q| q.trim() == typed) {
                w.gt_q.set(String::new());
            }
            // The clock part of what was typed (`2026-12-08 10:06` -> `10:06`); a relative `-15m` always says where it landed.
            let typed_clock = typed.rsplit([' ', 'T']).next().unwrap_or(&typed);
            let after = if !typed.starts_with('-') && clock(&ts).starts_with(typed_clock) { String::new() } else { format!(" — first line after {}", fmt_clock(target)) };
            let src = f2.raw(n).map(|(_, src)| src).unwrap_or_default();
            w.did(format!("Went to {ts} · {src}{after}"), Undo::Line(prev));
        })
    });
    Ok(json!({ "time": fmt_clock(target) }))
}

/// Selects the next (or previous) Error or Fatal line after the selected one.
fn jump_error(cx: &Ctx, forward: bool) -> Result<Value, String> {
    jump_marked(cx, ERROR_MARK, forward)
}

/// Selects the next (or previous) line with the marker `mark` (Error, or
/// Warn) after the selected one of the View of `cx`: the status bar's
/// counts, and Next Error. Looked for off the UI thread, under the View's
/// owner (a tab closed meanwhile selects nothing).
pub fn jump_marked(cx: &Ctx, mark: u32, forward: bool) -> Result<Value, String> {
    let word = if mark == ERROR_MARK { "error" } else { "warning" };
    let v = cx.tab_view()?;
    let sp = v.file.get_untracked().ok_or(NO_LOG)?;
    let from = v.selected.get_untracked();
    let cx = cx.clone();
    // With a Filter on, the next one is the next the Filter lets through (the count in the status bar is of those).
    let pass = v.passing.get_untracked().filter(|p| p.space == sp.key()).and_then(|p| match p.rows {
        log_core::filter::FilterPass::Rows(r) => Some(r),
        log_core::filter::FilterPass::All { .. } => None,
    });
    v.owner.run(|| spawn(async move {
        let f = sp.space.clone();
        let found = blocking(move || {
            const CHUNK: usize = 4096;
            if let Some(rows) = pass {
                let want = if mark == ERROR_MARK { 2 } else { 1 };
                return if forward {
                    let start = rows.partition_point(from.map_or(0, |n| n + 1));
                    (start..rows.len()).filter_map(|i| rows.get(i)).find(|r| f.level_at(*r) == want)
                } else {
                    let end = rows.partition_point(from.unwrap_or(f.len()).min(f.len()));
                    (0..end).rev().filter_map(|i| rows.get(i)).find(|r| f.level_at(*r) == want)
                };
            }
            if forward {
                let mut at = from.map_or(0, |n| n + 1);
                while at < f.len() {
                    let rows = f.parsed(at, CHUNK);
                    if let Some(i) = rows.iter().position(|r| r.marker == Some(mark)) {
                        return Some(at + i);
                    }
                    at += rows.len().max(1);
                }
                None
            } else {
                // A chunk at a time, as forward: a row read alone reads only it.
                let mut end = from.unwrap_or(f.len()).min(f.len());
                while end > 0 {
                    let at = end.saturating_sub(CHUNK);
                    let rows = f.parsed(at, end - at);
                    if let Some(i) = rows.iter().rposition(|r| r.marker == Some(mark)) {
                        return Some(at + i);
                    }
                    end = at;
                }
                None
            }
        })
        .await;
        match found {
            Ok(Some(n)) => cx.show_line(n),
            _ => {
                cx.note(format!("No {word} {} this line", if forward { "after" } else { "before" }));
            }
        }
    }));
    Ok(Value::Null)
}

// ----- opening, running, ranking ---------------------------------------------

pub fn open(w: Ws) {
    let p = w.palette;
    w.close_picker();
    p.q.set(String::new());
    p.sel.set(0);
    p.open.set(true);
    set_timeout(std::time::Duration::from_millis(30), move || p.field.focus());
}

/// Closing forgets what was typed.
pub fn close(w: Ws) {
    w.palette.open.set(false);
    w.palette.q.set(String::new());
}

fn toggle(w: Ws) {
    if w.palette.open.get() { close(w) } else { open(w) }
}

/// Runs `c` from the palette: it closes, and `c` becomes the newest of Recently used.
pub fn run(w: Ws, c: &Command) {
    close(w);
    let mut r = w.palette.recent.get();
    r.retain(|id| *id != *c.id);
    r.insert(0, c.id.to_string());
    r.truncate(MAX_RECENT);
    save_recent(&r);
    w.palette.recent.set(r);
    // What it could not do, it said (or there was nothing to say).
    let _ = c.call(&Ctx::shown(w));
}

/// Opens the Settings tab where `to` says.
pub fn to_settings(w: Ws, to: SettingsJump) {
    close(w);
    w.palette.jump.set(Some(to));
    w.show_page(Page::Settings);
}

/// Where each typed word first lands in `name` (any case), the letters they
/// cover, and the first place; `None` when a word is not in it.
pub fn hits(name: &str, words: &[String]) -> Option<(Vec<bool>, usize)> {
    let lower: Vec<char> = name.to_lowercase().chars().collect();
    let mut mask = vec![false; lower.len()];
    let mut first = usize::MAX;
    for w in words {
        let wc: Vec<char> = w.chars().collect();
        let at = (0..=lower.len().saturating_sub(wc.len())).find(|&i| lower.len() >= wc.len() && lower[i..i + wc.len()] == wc[..])?;
        first = first.min(at);
        for m in &mut mask[at..at + wc.len()] {
            *m = true;
        }
    }
    Some((mask, first))
}

pub fn words_of(q: &str) -> Vec<String> {
    q.to_lowercase().split_whitespace().map(str::to_string).collect()
}

/// A row of the list: a heading, a command, or a setting.
#[derive(Clone)]
enum Row {
    Head(&'static str),
    Cmd(Command, Vec<bool>),
    Set(Setting, Vec<bool>),
}

/// What a View offers a Command: see [`available`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Here {
    /// The View is the one the window shows (a Command on the window can run).
    pub shown: bool,
    /// A log tab (not Settings or another page).
    pub in_log: bool,
    /// A Live Log Space's tab.
    pub live: bool,
    /// The tab has a Terminal (a Live Log Space that follows a Device).
    pub term: bool,
    /// The tab is a Terminal Log Space (its Log Terminal's own Commands; never for an agent).
    pub log_terminal: bool,
}

impl Here {
    /// What View `view` offers: the View shown is a log tab while no page
    /// covers it; an Agent Tab in the background always is (tracked: the
    /// palette's list follows it).
    pub fn of(w: Ws, view: ViewId) -> Self {
        let shown = w.shown.get() == view;
        if shown {
            let in_log = w.page.with(|p| p.is_none());
            let live = in_log && crate::view_nav::shows_live(w);
            // The Terminal's commands only where there is a Terminal.
            let term = in_log && crate::terminal::has_terminal(w);
            let log_terminal = in_log && crate::live::terminal_ui::is_here(w);
            return Here { shown, in_log, live, term, log_terminal };
        }
        // The user's View while an Agent Tab shows: kept in its Log Space, nothing runs on it.
        let Some(v) = w.view(view).filter(|_| !view.is_user()) else { return Here::default() };
        let Some((id, part)) = v.file.with(|f| f.as_ref().map(|f| (f.id, f.part))) else { return Here { in_log: true, ..Here::default() } };
        let live = part.is_none() && crate::live::is_live(w, id);
        let term = crate::live::devices_of(w, id).iter().any(|d| w.dev.list.with(|l| crate::terminal::shell_device(d, l)).is_some());
        Here { shown, in_log: true, live, term, log_terminal: false }
    }

    /// Whether `c` can run here; `Err` says why not, in a few English words.
    pub fn allows(self, c: &Command) -> Result<(), &'static str> {
        if c.id == "command_palette.toggle" {
            return Err("opens the Command Palette itself");
        }
        if !self.shown && c.scope == Scope::Window {
            return Err(cmd_ctx::OFF_SCREEN);
        }
        if c.log_only && !self.in_log {
            return Err("only in a log tab");
        }
        if !self.live && LIVE_ONLY.contains(&c.id.as_str()) {
            return Err("only in a Live Log Space");
        }
        if !self.log_terminal && crate::live::terminal::is_log_terminal_command(&c.id) {
            return Err("only in a Terminal Log Space");
        }
        if !self.term && crate::terminal::needs_terminal(&c.id) {
            return Err("needs a Terminal (a Live Log Space that follows a Device)");
        }
        Ok(())
    }
}

/// Whether Command `c` can run on View `view` (the one shown, or an Agent
/// Tab's): the Command Palette lists only these on the View shown, and
/// MCP's `run_command` refuses the others with the reason.
pub fn available(w: Ws, view: ViewId, c: &Command) -> Result<(), &'static str> {
    Here::of(w, view).allows(c)
}

/// What the list shows for what is typed, in the tab shown; and how many commands.
fn rows(w: Ws) -> (Vec<Row>, usize, usize) {
    rows_in(w, Here::of(w, w.shown.get()))
}

/// [`rows`] for the tab `here` says. The list and the count read `here` from
/// a memo: `Here::of` reads the shown file and the Live info, which every Live
/// batch writes, while `Here` itself changes only with the tab.
fn rows_in(w: Ws, here: Here) -> (Vec<Row>, usize, usize) {
    let p = w.palette;
    let in_log = here.in_log;
    let avail: Vec<Command> = p.commands.with(|v| v.iter().filter(|c| c.palette && here.allows(c).is_ok()).cloned().collect());
    let words = words_of(&p.q.get());
    if words.is_empty() {
        let recent: Vec<Command> = p.recent.with(|r| r.iter().filter_map(|id| avail.iter().find(|c| *c.id == **id).cloned()).collect());
        let mut out = Vec::new();
        if !recent.is_empty() {
            out.push(Row::Head("Recently used"));
            out.extend(recent.iter().map(|c| Row::Cmd(c.clone(), Vec::new())));
        }
        out.push(Row::Head("All commands"));
        out.extend(avail.iter().filter(|c| !recent.iter().any(|r| r.id == c.id)).map(|c| Row::Cmd(c.clone(), Vec::new())));
        return (out, avail.len(), 0);
    }
    let mut cmds: Vec<(Command, Vec<bool>, usize)> = avail.iter().filter_map(|c| hits(&c.name(), &words).map(|(m, f)| (c.clone(), m, f))).collect();
    cmds.sort_by_key(|x| x.2);
    let mut sets: Vec<(Setting, Vec<bool>, usize)> = SETTINGS.iter().filter_map(|s| hits(s.label, &words).map(|(m, f)| (*s, m, f))).collect();
    sets.sort_by_key(|x| x.2);
    let (nc, ns) = (cmds.len(), sets.len());
    let cmd_rows: Vec<Row> = cmds.into_iter().map(|(c, m, _)| Row::Cmd(c, m)).collect();
    let mut set_rows: Vec<Row> = Vec::new();
    if ns > 0 {
        set_rows.push(Row::Head("Settings"));
        set_rows.extend(sets.into_iter().map(|(s, m, _)| Row::Set(s, m)));
    }
    // In Settings, the settings come first.
    let out = if in_log { [cmd_rows, set_rows].concat() } else { [set_rows, cmd_rows].concat() };
    (out, nc, ns)
}

/// The rows that can be picked (no headings).
fn pickable(rows: &[Row]) -> Vec<Row> {
    rows.iter().filter(|r| !matches!(r, Row::Head(_))).cloned().collect()
}

fn run_row(w: Ws, r: &Row) {
    match r {
        Row::Cmd(c, _) => run(w, c),
        Row::Set(s, _) => to_settings(w, SettingsJump::Setting(s.key)),
        Row::Head(_) => {}
    }
}

fn run_selected(w: Ws) {
    let (rows, _, _) = rows(w);
    let pick = pickable(&rows);
    if let Some(r) = pick.get(w.palette.sel.get()).or(pick.first()) {
        run_row(w, &r.clone());
    }
}

// ----- shortcuts --------------------------------------------------------------

/// A Keymap shortcut as nsh writes keystrokes (`cmd-alt-b` -> `mod+alt+b`).
pub(crate) fn stroke_of(s: &keymap::Shortcut) -> String {
    let mut out = String::new();
    if s.cmd {
        out.push_str("mod+");
    }
    if s.alt {
        out.push_str("alt+");
    }
    if s.shift {
        out.push_str("shift+");
    }
    out.push_str(&s.key);
    out
}

/// A modifier of a shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mod {
    /// `mod`: ⌘ on macOS, Ctrl elsewhere.
    Cmd,
    Ctrl,
    Alt,
    Shift,
}

/// The modifiers as `platform` writes them before the key: on macOS their
/// glyphs in the order given (`⌘⌥`), elsewhere `Ctrl+Alt+Shift+` in that
/// order whatever the order given (⌘ and ⌃ both are Ctrl there).
pub fn mods_label(mods: &[Mod], platform: Platform) -> String {
    if platform == Platform::MacOs {
        return mods
            .iter()
            .map(|m| match m {
                Mod::Cmd => '⌘',
                Mod::Ctrl => '⌃',
                Mod::Alt => '⌥',
                Mod::Shift => '⇧',
            })
            .collect();
    }
    let mut out = String::new();
    if mods.iter().any(|m| matches!(m, Mod::Cmd | Mod::Ctrl)) {
        out.push_str("Ctrl+");
    }
    if mods.contains(&Mod::Alt) {
        out.push_str("Alt+");
    }
    if mods.contains(&Mod::Shift) {
        out.push_str("Shift+");
    }
    out
}

/// A key (gpui's lowercase name: `b`, `enter`, `space`, `f5`) as `platform`
/// writes it: Enter is ↵ on macOS and `Enter` elsewhere; the arrows are
/// glyphs everywhere.
fn key_name(key: &str, platform: Platform) -> String {
    let mac = platform == Platform::MacOs;
    match key {
        "enter" if mac => "↵".to_string(),
        "enter" => "Enter".to_string(),
        "escape" => "Esc".to_string(),
        "up" => "↑".to_string(),
        "down" => "↓".to_string(),
        "left" => "←".to_string(),
        "right" => "→".to_string(),
        "space" => "Space".to_string(),
        "backspace" if mac => "⌫".to_string(),
        "backspace" => "Backspace".to_string(),
        "tab" if mac => "⇥".to_string(),
        "tab" => "Tab".to_string(),
        k if k.chars().count() == 1 => k.to_uppercase(),
        k => {
            let mut c = k.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

/// A shortcut as `platform` writes it: `⌘⌥B` on macOS (the modifiers in the
/// order given), `Ctrl+Alt+B` on Windows and Linux.
pub fn shortcut_label(mods: &[Mod], key: &str, platform: Platform) -> String {
    mods_label(mods, platform) + &key_name(key, platform)
}

/// A stroke as nsh writes it (`mod+alt+b`, `mod++` for the `+` key) as
/// `platform` writes it: `⌘⌥B` on macOS, `Ctrl+Alt+B` elsewhere.
pub fn stroke_label(stroke: &str, platform: Platform) -> String {
    let (mods, key) = match stroke.rsplit_once('+') {
        // `+` itself, alone or after modifiers.
        Some(("", "")) => ("", "+"),
        Some((m, "")) if m.ends_with('+') => (&m[..m.len() - 1], "+"),
        Some((m, k)) => (m, k),
        None => ("", stroke),
    };
    let mods: Vec<Mod> = mods
        .split('+')
        .filter_map(|p| match p {
            "mod" | "cmd" => Some(Mod::Cmd),
            "ctrl" => Some(Mod::Ctrl),
            "alt" => Some(Mod::Alt),
            "shift" => Some(Mod::Shift),
            _ => None,
        })
        .collect();
    shortcut_label(&mods, &key.to_lowercase(), platform)
}

/// `mod+alt+b` -> `⌘⌥B` on macOS, `Ctrl+Alt+B` on Windows and Linux.
pub fn key_label(stroke: &str) -> String {
    stroke_label(stroke, Platform::current())
}

/// Binds the shortcut of every command of the registry (again whenever it changes).
pub fn palette_keys(w: Ws) -> impl IntoElement {
    let p = w.palette;
    dynamic(move || {
        let apple = apple_keys();
        for c in p.commands.get() {
            let (stroke, _) = p.key_of(&c);
            if stroke.is_empty() || Keystroke::parse_with(&stroke, apple).is_err() {
                continue;
            }
            // A shortcut pressed while the palette shows closes it first.
            on_key(&stroke, move |_| {
                if c.id != "command_palette.toggle" {
                    close(w);
                }
                let _ = c.call(&Ctx::shown(w));
            });
        }
        view()
    })
}

// ----- Recently used, kept across restarts -------------------------------------

fn load_recent() -> Vec<String> {
    crate::config_file::read("palette_recent").map(|t| t.lines().filter(|l| !l.is_empty()).take(MAX_RECENT).map(str::to_string).collect()).unwrap_or_default()
}

fn save_recent(r: &[String]) {
    crate::config_file::write("palette_recent", &r.join("\n"));
}

// ----- the overlay -------------------------------------------------------------

// ----- the overlays' own lengths ------------------------------------------------
// Shared by the Command Palette and the theme list (`theme_ui`), which look alike.

/// From the window's top to the dialog.
pub(crate) const OVERLAY_TOP: f32 = 64.0; // token-ok: the palette's place in the window
/// The tallest the dialog gets, and its list.
pub(crate) const DIALOG_MAX_H: f32 = 560.0; // token-ok: the palette's tallest
pub(crate) const LIST_H: f32 = 470.0; // token-ok: the palette's list, under its tallest
/// The field bar: a 14 pt field with room above and below.
pub(crate) const FIELD_BAR_H: f32 = 42.0; // token-ok: the palette's field bar
/// The Command Palette's width.
const PALETTE_W: f32 = 600.0; // token-ok: the palette's own width

/// A name with the typed words in accent, the group part fainter. One
/// weight throughout: the rest of the name keeps its place as words are
/// typed (ticket 25).
fn name_text(name: &str, cut: usize, mask: &[bool]) -> Text {
    let mut out = ui("").text_size(px(font::LG));
    let chars: Vec<char> = name.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let hit = mask.get(i).copied().unwrap_or(false);
        let head = i < cut;
        let mut j = i;
        while j < chars.len() && mask.get(j).copied().unwrap_or(false) == hit && (j < cut) == head {
            j += 1;
        }
        let seg: String = chars[i..j].iter().collect();
        let color = if hit { pal::ACCENT_TEXT.get() } else if head { pal::HINT.get() } else { pal::FG.get() };
        out = out.child(text(SharedString::from(seg)).text_color(rgb(color)));
        i = j;
    }
    out
}

fn tag(label: &str, fg: u32, bg: u32) -> View {
    view().px(px(sp::SM)).py(px(1.0)).rounded(px(radius::MD)).bg(rgb(bg)).child(ui(label.to_string()).text_size(px(font::CAP)).text_color(rgb(fg)))
}

const KEYBOARD: &str = "M1.5 4.5h13v7h-13z M4 7h1 M7 7h1 M10 7h1 M5 9.5h6";
const PROMPT: &str = "M3 4.5l3 3.5-3 3.5 M8 11.5h5";

pub fn palette_overlay(w: Ws) -> impl IntoElement {
    let p = w.palette;
    when(move || p.open.get(), move || {
        // Its keys, only while it shows: they work in the field too.
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| close(w));
        on_key_with("down", always, move |_| {
            let n = pickable(&rows(w).0).len();
            if n > 0 {
                p.sel.set((p.sel.get() + 1).min(n - 1));
            }
        });
        on_key_with("up", always, move |_| p.sel.set(p.sel.get().saturating_sub(1)));
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .pt(px(OVERLAY_TOP))
            .test_id("palette-overlay")
            .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(rgba(pal::BACKDROP.get())).test_id("palette-backdrop").on_press(move || close(w)))
            .child(dialog(w))
    })
}

/// The palette's box: the field, the list, the hints.
fn dialog(w: Ws) -> View {
    dialog_surface(PALETTE_W)
        .max_h(px(DIALOG_MAX_H))
        .overflow_hidden()
        .label("Command Palette")
        .test_id("palette")
        .on_press(|| {})
        .child(field_bar(w))
        // No flex_1: the box has a max height, not a height, so a basis of 0 would collapse the list.
        .child(scroll().min_h(px(0.0)).max_h(px(LIST_H)).child(list(w)))
        .child(foot(w))
}

/// The field to type in, and where the commands come from.
fn field_bar(w: Ws) -> View {
    let p = w.palette;
    let scope = move || {
        SharedString::from(match w.page.get() {
            Some(pg) => format!("in {}", pg.label()),
            None => format!("in {}", w.space_name()),
        })
    };
    view()
        .h(px(FIELD_BAR_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .pl(px(sp::XL2))
        .pr(px(sp::XL))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .child(icon(PROMPT, size::ICON).text_color(rgb(pal::FAINT.get())))
        .child(
            input()
                .flex_1()
                .font_family(SANS)
                .text_size(px(font::TITLE))
                .placeholder("Run a command…")
                .label("Run a command")
                .value(p.q)
                .on_change(move |s: &str| {
                    p.q.set(s.to_string());
                    p.sel.set(0);
                })
                .on_submit(move |_: &str| run_selected(w))
                .element_ref(&p.field)
                .test_id("pal-input"),
        )
        .child(ui(scope).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id("pal-scope"))
}

/// The keys to use, and how many commands and settings are listed.
fn foot(w: Ws) -> View {
    let here = computed(move || Here::of(w, w.shown.get()));
    let count = move || {
        let (_, nc, ns) = rows_in(w, here.get());
        let mut t = format!("{}", plural(nc, "command"));
        if ns > 0 {
            t.push_str(&format!(" · {}", plural(ns, "setting")));
        }
        if w.page.with(|p| p.is_some()) {
            t.push_str(" · log commands hidden here");
        }
        SharedString::from(t)
    };
    let hint = |k: &'static str, t: &'static str| view().flex_row().gap(px(sp::XS)).child(mono(k).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))).child(ui(t).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
    view()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::XL2))
        .px(px(sp::XL))
        .py(px(sp::SM))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .child(hint("↑↓", "choose"))
        .child(hint("↵", "run"))
        .child(hint("Esc", "close"))
        .child(spacer())
        .child(ui(count).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id("pal-count"))
}

/// The list: headings, commands and settings for what is typed.
fn list(w: Ws) -> impl IntoElement {
    let p = w.palette;
    let here = computed(move || Here::of(w, w.shown.get()));
    dynamic(move || {
        let (rows, nc, _) = rows_in(w, here.get());
        let sel = p.sel.get();
        let q = p.q.get();
        let mut v = view().p(px(sp::XS));
        let mut k = 0usize;
        for r in rows {
            match r {
                Row::Head(h) => {
                    v = v.child(view().pt(px(sp::MD)).pb(px(sp::TINY)).px(px(sp::LG)).child(ui(h.to_uppercase()).text_size(px(font::CAP)).font_weight(weight::semibold()).text_color(rgb(pal::FAINT.get()))));
                }
                Row::Cmd(c, mask) => {
                    v = v.child(cmd_row(w, c, &mask, k == sel));
                    k += 1;
                }
                Row::Set(s, mask) => {
                    v = v.child(set_row(w, s, mask, k == sel));
                    k += 1;
                }
            }
        }
        if nc == 0 && !q.trim().is_empty() {
            v = v.child(no_match(w, q.trim().to_string()));
        }
        v
    })
}

/// A command: its name, On/Off, Changed, its shortcut and the keyboard button.
fn cmd_row(w: Ws, c: Command, mask: &[bool], on_row: bool) -> View {
    let (stroke, changed) = w.palette.key_of(&c);
    let name = c.name();
    let cut = c.group.chars().count() + 2;
    let mut row = view()
        .h(px(size::FIELD_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .pl(px(sp::LG))
        .pr(px(sp::SM))
        .rounded(px(radius::MD))
        .cursor_pointer()
        .bg(rgb(if on_row { pal::ACCENT_ROW.get() } else { pal::BG.get() }))
        .hover(|s| s.bg(rgb(if on_row { pal::ACCENT_ROW.get() } else { pal::HOVER.get() })))
        .label(name.clone())
        .test_id(&format!("pal-{}", c.id.replace('.', "-")))
        .on_press({
            let c = c.clone();
            move || run(w, &c)
        })
        .child(name_text(&name, cut, mask).flex_1().min_w(px(0.0)).truncate());
    if let Some(on) = c.on {
        row = row.child(if on(w) { tag("On", pal::OK_TEXT.get(), pal::OK_SOFT.get()) } else { tag("Off", pal::HINT.get(), pal::CHROME.get()) });
    }
    if changed {
        row = row.child(tag("Changed", pal::HINT.get(), pal::CHROME.get()));
    }
    if !stroke.is_empty() {
        row = row.child(
            view().px(px(sp::SM)).py(px(1.0)).rounded(px(radius::MD)).border_1().border_color(rgb(pal::LINE.get())).bg(rgb(pal::RULER.get())).child(mono(key_label(&stroke)).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get()))),
        );
    }
    // The keyboard button: change the shortcut on Settings' Keymap page, without running the command.
    row.child(
        view()
            .w(px(size::BTN_SM))
            .h(px(size::BTN_SM))
            .rounded(px(radius::MD))
            .items_center()
            .justify_center()
            .opacity(if on_row { 1.0 } else { 0.35 })
            .hover(|s| s.bg(rgb(pal::HOVER.get())).opacity(1.0))
            .label("Change shortcut")
            .test_id(&format!("pal-rebind-{}", c.id.replace('.', "-")))
            .on_press(move || to_settings(w, SettingsJump::Rebind(c.id.clone())))
            .child(icon(KEYBOARD, size::ICON).text_color(rgb(pal::HINT.get()))),
    )
}

/// A setting: "Settings: <name>" and its page; a press shows it in Settings.
fn set_row(w: Ws, s: Setting, mask: Vec<bool>, on_row: bool) -> View {
    let name = format!("Settings: {}", s.label);
    let mut m = vec![false; "Settings: ".len()];
    m.extend(mask);
    view()
        .h(px(size::FIELD_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .pl(px(sp::LG))
        .pr(px(sp::LG))
        .rounded(px(radius::MD))
        .cursor_pointer()
        .bg(rgb(if on_row { pal::ACCENT_ROW.get() } else { pal::BG.get() }))
        .hover(|st| st.bg(rgb(if on_row { pal::ACCENT_ROW.get() } else { pal::HOVER.get() })))
        .label(name.clone())
        .test_id(&format!("pal-setting-{}", s.key))
        .on_press(move || to_settings(w, SettingsJump::Setting(s.key)))
        .child(name_text(&name, "Settings: ".len(), &m).flex_1().min_w(px(0.0)).truncate())
        .child(ui(s.page).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())))
}

/// No command has what is typed: offer to search the settings for it.
fn no_match(w: Ws, typed: String) -> View {
    let search = typed.clone();
    view()
        .pt(px(sp::XL2))
        .pb(px(sp::XL))
        .px(px(sp::LG))
        .gap(px(sp::MD))
        .child(ui(format!("No command matches “{typed}”.")).text_size(px(font::LG)).text_color(rgb(pal::FG2.get())))
        .child(
            view()
                .cursor_pointer()
                .test_id("pal-search-settings")
                .on_press(move || to_settings(w, SettingsJump::Search(search.clone())))
                .child(ui(format!("Search settings for “{typed}” →")).text_size(px(font::LG)).text_color(rgb(pal::ACCENT.get()))),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_must_be_in_the_name_and_letters_are_not_picked_one_by_one() {
        let w = words_of("go TIME");
        let (mask, first) = hits("Navigate: Go to Time…", &w).unwrap();
        assert_eq!(first, 10);
        assert!(mask[10] && mask[11] && mask[16] && !mask[12]);
        assert!(hits("Workspace: Open Files…", &words_of("wrap")).is_none());
        assert!(hits("Navigate: Next Error", &words_of("err")).is_some());
    }

    #[test]
    fn a_command_is_available_only_where_the_tab_offers_it() {
        let cmd = |id: &'static str, log_only| Command { log_only, ..Command::window(id, "G", "T", |_| {}) };
        let settings = Here { shown: true, ..Here::default() };
        let log = Here { shown: true, in_log: true, ..Here::default() };
        let live = Here { shown: true, in_log: true, live: true, term: false, log_terminal: false };
        let device = Here { shown: true, in_log: true, live: true, term: true, log_terminal: false };
        assert_eq!(settings.allows(&cmd("workspace.open", false)), Ok(()));
        assert_eq!(settings.allows(&cmd("marker.add", true)), Err("only in a log tab"));
        assert_eq!(log.allows(&cmd("marker.add", true)), Ok(()));
        assert_eq!(log.allows(&cmd("navigate.next_break", true)), Err("only in a Live Log Space"));
        assert_eq!(live.allows(&cmd("navigate.next_break", true)), Ok(()));
        let term = cmd("terminal./smoke", true);
        assert_eq!(live.allows(&term), Err("needs a Terminal (a Live Log Space that follows a Device)"));
        assert_eq!(device.allows(&term), Ok(()));
        assert!(device.allows(&cmd("command_palette.toggle", false)).is_err());
        // The builtins: the palette's own toggle is never listed.
        assert!(builtin().iter().filter(|c| device.allows(c).is_err()).all(|c| c.id == "command_palette.toggle"));
    }

    /// An Agent Tab in the background runs the Commands on a View; those on
    /// the window only where they show.
    #[test]
    fn a_view_in_the_background_runs_only_commands_on_a_view() {
        let hidden = Here { shown: false, in_log: true, live: true, term: false, log_terminal: false };
        let on_view = Command { log_only: true, ..Command::view("navigate.next_error", "Navigate", "Next Error", |_| Ok(Value::Null)) };
        let on_window = Command { log_only: true, ..Command::window("panel.filter", "Panel", "Filter", |_| {}) };
        let shared = Command::shared("sidebar.toggle_right", "Dock", "Right Sidebar", |_| {});
        assert_eq!(hidden.allows(&on_view), Ok(()));
        assert_eq!(hidden.allows(&on_window), Err(cmd_ctx::OFF_SCREEN));
        assert_eq!(hidden.allows(&shared), Ok(()));
        let shown = Here { shown: true, ..hidden };
        assert!([on_view, on_window, shared].iter().all(|c| shown.allows(c).is_ok()));
        // The builtins on a View: every Navigate Command.
        for c in builtin().iter().filter(|c| c.group == "Navigate") {
            assert_eq!(c.scope, Scope::View, "{}", c.id);
        }
    }

    #[test]
    fn shortcuts_read_as_the_tooltips_write_them() {
        let mac = Platform::MacOs;
        assert_eq!(stroke_label("mod+alt+1", mac), "⌘⌥1");
        assert_eq!(stroke_label("ctrl+g", mac), "⌃G");
        assert_eq!(stroke_label("mod+shift+o", mac), "⌘⇧O");
        assert_eq!(stroke_label("mod+,", mac), "⌘,");
        assert_eq!(stroke_label("shift+enter", mac), "⇧↵");
        assert_eq!(stroke_label("mod+up", mac), "⌘↑");
        // The order of the stroke stays on macOS.
        assert_eq!(stroke_label("shift+mod+c", mac), "⇧⌘C");
        let s = keymap::Shortcut::parse("cmd-alt-b").unwrap();
        assert_eq!(stroke_of(&s), "mod+alt+b");
    }

    #[test]
    fn shortcuts_read_as_windows_and_linux_write_them() {
        for p in [Platform::Windows, Platform::Linux] {
            assert_eq!(stroke_label("mod+alt+1", p), "Ctrl+Alt+1");
            assert_eq!(stroke_label("ctrl+g", p), "Ctrl+G");
            assert_eq!(stroke_label("mod+shift+o", p), "Ctrl+Shift+O");
            assert_eq!(stroke_label("mod+,", p), "Ctrl+,");
            assert_eq!(stroke_label("mod+.", p), "Ctrl+.");
            assert_eq!(stroke_label("shift+enter", p), "Shift+Enter");
            assert_eq!(stroke_label("mod+++", p), "Ctrl++");
            assert_eq!(stroke_label("mod++", p), "Ctrl++");
            // Ctrl, Alt, Shift whatever the order of the stroke.
            assert_eq!(stroke_label("shift+alt+mod+b", p), "Ctrl+Alt+Shift+B");
            assert_eq!(stroke_label("ctrl+`", p), "Ctrl+`");
            assert_eq!(mods_label(&[Mod::Shift], p), "Shift+");
            let label = stroke_label("mod+ctrl+alt+shift+tab", p);
            assert_eq!(label, "Ctrl+Alt+Shift+Tab");
            assert!(!label.contains(['⌘', '⌥', '⇧', '⌃']));
        }
        assert_eq!(mods_label(&[Mod::Shift], Platform::MacOs), "⇧");
    }
}
