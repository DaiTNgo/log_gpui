//! Commands for what the user does on a View with the mouse that was no
//! Command yet (openspec agent-group-mcp, tasks 5.1–5.7): Search, Filter,
//! Columns, going to and selecting rows, Bookmarks, Markers, Highlight Rules
//! and Focus Tabs, each with `args` instead of a press.
//!
//! Each acts on the View of its [`Ctx`] (`Scope::View`): on an Agent Tab in
//! the background it changes only that View's signals (nothing of the
//! user's tab, the window's list or the tab shown); on the View shown it
//! does what the UI does there, through the UI's own functions (the status
//! bar's note and Undo included). What every View shares (Bookmarks,
//! Markers, the Bookmarks lists, Highlight Rules) changes as when the user
//! changes it. Each gives back what it did, as JSON (MCP's `run_command`
//! answers with it).
//!
//! They join the Command Palette's registry in `palette_ui::builtin`, in
//! their groups' places; those that mean nothing without `args` are left
//! out of the palette's list (`palette: false`).

use crate::cmd_args::{Arg, ArgKind};
use crate::cmd_ctx::{Ctx, NO_LOG};
use crate::filter_hl::{ColInfo, RULE_COLOR_NAMES, rule_colors};
use crate::focus_pane::FTab;
use crate::marks::SWATCH_NAMES;
use crate::palette_ui::Command;
use crate::state::{Cols, SharedSpace, TabView};
use log_core::filter::ValueState;
use serde_json::{Value, json};

/// A Command on the View of its run, for a log tab, listed in the Command
/// Palette (it can run without `args`).
pub fn both(id: &'static str, group: &'static str, title: &'static str, args: &'static [Arg], run: fn(&Ctx) -> Result<Value, String>) -> Command {
    Command { log_only: true, args, ..Command::view(id, group, title, run) }
}

/// [`both`], left out of the Command Palette's list: it means nothing without `args`.
pub fn agent(id: &'static str, group: &'static str, title: &'static str, args: &'static [Arg], run: fn(&Ctx) -> Result<Value, String>) -> Command {
    Command { palette: false, ..both(id, group, title, args, run) }
}

// ----- reading `args` ----------------------------------------------------------

/// The Log Space (or File View) View `v` shows, as read.
fn space_of(v: TabView) -> Result<SharedSpace, String> {
    v.file.get_untracked().ok_or_else(|| NO_LOG.to_string())
}

/// Argument `name` as a whole number.
fn int(cx: &Ctx, name: &str) -> Option<i64> {
    cx.arg(name).and_then(Value::as_i64)
}

/// Argument `name` as a row of a view of `len` rows.
fn row_arg(cx: &Ctx, name: &str, len: usize) -> Result<usize, String> {
    let n = int(cx, name).ok_or_else(|| format!("missing `{name}`"))?;
    row_in(n, len)
}

fn row_in(n: i64, len: usize) -> Result<usize, String> {
    match usize::try_from(n) {
        Ok(n) if n < len => Ok(n),
        _ if len == 0 => Err("this view has no rows".into()),
        _ => Err(format!("row {n} is not in this view: its rows are 0 to {}", len - 1)),
    }
}

/// Argument `name` as rows of a view of `len` rows: sorted, no repeats, at least one.
fn rows_arg(cx: &Ctx, name: &str, len: usize) -> Result<Vec<usize>, String> {
    let given = cx.arg(name).and_then(Value::as_array).ok_or_else(|| format!("missing `{name}`"))?;
    let mut rows = given.iter().map(|n| row_in(n.as_i64().unwrap_or(-1), len)).collect::<Result<Vec<_>, _>>()?;
    rows.sort_unstable();
    rows.dedup();
    if rows.is_empty() {
        return Err(format!("`{name}` holds no row"));
    }
    Ok(rows)
}

/// Argument `name` as texts (none: empty).
fn texts(cx: &Ctx, name: &str) -> Vec<String> {
    cx.arg(name).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}

// ----- 5.1 Search ------------------------------------------------------------

/// What Search: Set Regex takes.
pub const SET_REGEX: &[Arg] = &[Arg::required("on", ArgKind::Bool, "true: the Search Expression is one regex over the whole line; false: words joined by && and ||, \"quotes\" for a phrase.")];

/// Search: Clear: the Search field of the View emptied (no Matches).
pub fn clear_search(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    v.query.set(String::new());
    Ok(json!({ "query": "" }))
}

/// Search: Set Regex: the Regex switch of the View, on or off.
pub fn set_regex(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let on = cx.flag("on").ok_or("missing `on`")?;
    v.regex.set(on);
    Ok(json!({ "on": on, "query": v.query.get_untracked() }))
}

// ----- 5.2 Filter --------------------------------------------------------------

const COLUMN: Arg = Arg::required("column", ArgKind::Text, "A column the Filter can use, by its key or its name as the Filter panel shows it (level, LEVEL, module, a field of the lines).");

/// What Filter: Set Values takes.
pub const FILTER_SET: &[Arg] = &[
    COLUMN,
    Arg::optional("show", ArgKind::Texts, "Values of the column to Show (a row passes when it holds one of the shown values)."),
    Arg::optional("hide", ArgKind::Texts, "Values of the column to Hide (a row holding one never passes)."),
    Arg::optional("off", ArgKind::Texts, "Values of the column that no longer show nor hide."),
    Arg::optional("only", ArgKind::Bool, "true: every other value and Custom Value of the column goes off first."),
];

/// What Filter: Set Custom Value takes.
pub const FILTER_CUSTOM: &[Arg] = &[
    COLUMN,
    Arg::required("text", ArgKind::Text, "The Custom Value: rows whose value in the column contains it, in any case, no regex."),
    Arg::optional("state", ArgKind::OneOf(&["show", "hide", "off"]), "show (left out), hide, or off (the Custom Value goes)."),
];

/// What Filter: Clear Column takes.
pub const FILTER_COLUMN: &[Arg] = &[COLUMN];

/// What Filter: Set Time Range takes.
pub const TIME_RANGE: &[Arg] = &[
    Arg::optional("from", ArgKind::Text, "The first time, in any form a line has (10:30, 2026-12-08 10:30:00) or back from the newest line (-15m); \"\" empties it; left out: as it is."),
    Arg::optional("to", ArgKind::Text, "The last time, as `from`."),
];

/// What Filter: Pause / Resume takes.
pub const PAUSE: &[Arg] = &[Arg::optional("on", ArgKind::Bool, "true: paused (conditions kept, every line passes), false: applied; left out: switched.")];

/// The key of the Filter column `given` names in View `v` (its key or its
/// name, any case). Every column is taken while the View's columns are not
/// worked out yet.
fn filter_column(v: TabView, given: &str) -> Result<String, String> {
    let g = given.trim();
    if matches!(g.to_lowercase().as_str(), "time" | "timestamp") {
        return Err("the time is filtered by the Time Range (filter.set_time_range)".into());
    }
    let cols = v.columns.get_untracked();
    let found = cols.iter().find(|c| c.key == g).or_else(|| cols.iter().find(|c| c.key.eq_ignore_ascii_case(g) || c.name.eq_ignore_ascii_case(g)));
    match found {
        Some(c) if c.overflow => Err(format!("{} has too many values to filter (at most 1000): search for it instead", c.name)),
        Some(c) => Ok(c.key.clone()),
        None if cols.is_empty() && !g.is_empty() => Ok(g.to_string()),
        None => Err(format!("no column \"{g}\" to filter on here; there are: {}", cols.iter().filter(|c| !c.overflow).map(|c| c.key.as_str()).collect::<Vec<_>>().join(", "))),
    }
}

/// Column `key` gets a row in View `v`'s Filter panel (as "+ Filter by column" gives it).
fn in_panel(v: TabView, key: &str) {
    if !v.filter_columns.with_untracked(|c| c.iter().any(|c| c == key)) {
        v.filter_columns.update(|c| c.push(key.to_string()));
    }
}

/// How many conditions View `v`'s Filter has on: columns with one, and the Time Range.
fn conditions(v: TabView) -> usize {
    let time = !v.time_from.get_untracked().trim().is_empty() || !v.time_to.get_untracked().trim().is_empty();
    v.filter.with_untracked(|f| f.columns.iter().filter(|c| c.is_active()).count()) + time as usize
}

/// What View `v`'s Filter does with column `key` now: the values it shows
/// and hides (Custom Values quoted), and the Filter as a whole.
fn column_state(v: TabView, key: &str) -> Value {
    let info: Option<ColInfo> = v.columns.with_untracked(|c| c.iter().find(|c| c.key == key).cloned());
    let (show, hide) = v.filter.with_untracked(|f| f.column(key).map(|c| c.items(|x| info.as_ref().map_or_else(|| x.to_string(), |i| i.display(x)))).unwrap_or_default());
    json!({
        "column": key,
        "show": show,
        "hide": hide,
        "conditions": conditions(v),
        "paused": v.filter.with_untracked(|f| f.paused),
    })
}

/// Filter: Set Values: values of a column shown, hidden or off, as their
/// checkboxes in the Filter panel do.
pub fn set_filter(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    space_of(v)?;
    let key = filter_column(v, cx.text("column").unwrap_or_default())?;
    let (show, hide, off) = (texts(cx, "show"), texts(cx, "hide"), texts(cx, "off"));
    let only = cx.flag("only").unwrap_or(false);
    if show.is_empty() && hide.is_empty() && off.is_empty() && !only {
        return Err("give values in `show`, `hide` or `off`".into());
    }
    v.filter.update(|f| {
        if only {
            f.clear_column(&key);
        }
        for x in &off {
            f.set_value(&key, x, ValueState::Off);
        }
        for x in &show {
            f.set_value(&key, x, ValueState::Show);
        }
        for x in &hide {
            f.set_value(&key, x, ValueState::Hide);
        }
    });
    in_panel(v, &key);
    Ok(column_state(v, &key))
}

/// Filter: Set Custom Value: a Custom Value of a column added (shown or
/// hidden), or taken away, as "Find or add value" and its checkbox do.
pub fn set_custom(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    space_of(v)?;
    let key = filter_column(v, cx.text("column").unwrap_or_default())?;
    let text = cx.text("text").unwrap_or_default().trim().to_string();
    if text.is_empty() {
        return Err("`text` is empty".into());
    }
    let state = cx.text("state").unwrap_or("show");
    let folded = log_core::unicode_text::fold(&text);
    v.filter.update(|f| {
        // The same text, given before in another case, goes first.
        let old = f.column(&key).and_then(|c| c.customs().into_iter().find(|(t, _)| log_core::unicode_text::fold(t) == folded)).map(|(t, _)| t);
        if let Some(old) = old {
            f.remove_custom(&key, &old);
        }
        match state {
            "show" => {
                f.add_custom(&key, &text);
            }
            "hide" => {
                f.add_custom(&key, &text);
                f.cycle_custom(&key, &text);
            }
            _ => {}
        }
    });
    in_panel(v, &key);
    Ok(column_state(v, &key))
}

/// Filter: Clear Column: every condition of a column goes, and its row
/// leaves the Filter panel (its ×).
pub fn clear_column(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let key = filter_column(v, cx.text("column").unwrap_or_default())?;
    v.filter.update(|f| f.clear_column(&key));
    v.filter_columns.update(|c| c.retain(|x| *x != key));
    if cx.on_screen() {
        let fh = cx.w.fh;
        fh.open.update(|o| o.retain(|x| *x != key));
    }
    Ok(column_state(v, &key))
}

/// Filter: Set Time Range: From and To, as typed in the Filter panel.
pub fn set_time_range(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let (from, to) = (cx.text("from"), cx.text("to"));
    if from.is_none() && to.is_none() {
        return Err("give `from`, `to` or both (\"\" empties one)".into());
    }
    for t in [from, to].into_iter().flatten() {
        if !crate::filter_hl::time_ok(t) {
            return Err(format!("\"{t}\" is not a time: try 10:30, 2026-12-08 10:30:00 or -15m"));
        }
    }
    if let Some(t) = from {
        v.time_from.set(t.trim().to_string());
    }
    if let Some(t) = to {
        v.time_to.set(t.trim().to_string());
    }
    Ok(json!({ "from": v.time_from.get_untracked(), "to": v.time_to.get_untracked(), "conditions": conditions(v) }))
}

/// Filter: Clear Time Range: the Time Range's ×.
pub fn clear_time_range(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    crate::filter_hl::clear_time_range(cx.w, v);
    Ok(json!({ "conditions": conditions(v) }))
}

/// Filter: Pause / Resume: the conditions kept but not applied (every line
/// passes), or applied again.
pub fn pause_filter(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let on = cx.flag("on").unwrap_or(!v.filter.with_untracked(|f| f.paused));
    v.filter.update(|f| f.paused = on);
    Ok(json!({ "on": on, "conditions": conditions(v) }))
}

/// Whether the Filter of the View shown is paused (the palette's On/Off).
pub fn filter_paused(w: crate::state::Ws) -> bool {
    w.fh.paused()
}

/// Filter: Clear All: every condition and the Time Range go.
pub fn clear_filter(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    crate::filter_hl::clear_filter(cx.w, v);
    Ok(json!({ "conditions": 0 }))
}

// ----- 5.3 Columns -------------------------------------------------------------

const COLUMN_KEY: Arg = Arg::required("column", ArgKind::Text, "A column by its key or its name in the Column Headers (level, LEVEL, source, a field, a Detected Field).");

/// What Columns: Hide and Columns: Show take.
pub const COLUMN_ARGS: &[Arg] = &[COLUMN_KEY];

/// The key of the column `given` names in View `v` (its key, or its name in
/// any case); as given when none has it.
fn col_key(v: TabView, given: &str) -> String {
    let g = given.trim();
    if g.eq_ignore_ascii_case("timestamp") || g.eq_ignore_ascii_case("time") {
        return "time".into();
    }
    if g.eq_ignore_ascii_case("message") {
        return "message".into();
    }
    if let Some(c) = Cols::listed(&v.fmt_fields(), true).into_iter().find(|c| c.key() == g || c.key().eq_ignore_ascii_case(g) || c.name().eq_ignore_ascii_case(g)) {
        return c.key().to_string();
    }
    let det = v.det_cols.with_untracked(|d| d.iter().find(|d| d.as_str() == g).cloned());
    let col = || v.columns.with_untracked(|c| c.iter().find(|c| c.key == g).or_else(|| c.iter().find(|c| c.key.eq_ignore_ascii_case(g) || c.name.eq_ignore_ascii_case(g))).map(|c| c.key.clone()));
    det.or_else(col).unwrap_or_else(|| g.to_string())
}

/// The columns View `v` draws now, by key, MESSAGE last.
fn drawn(v: TabView) -> Vec<String> {
    let mut out: Vec<String> = v.layout().iter().map(|c| c.key().to_string()).collect();
    out.push("message".into());
    out
}

/// Columns: Hide: a column switched off, as "Hide column" of its header.
pub fn hide_column(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let given = cx.text("column").unwrap_or_default();
    let key = col_key(v, given);
    if matches!(key.as_str(), "time" | "message") {
        return Err("TIMESTAMP and MESSAGE always show".into());
    }
    let name = cx.w.hide_column_in(v, &key).ok_or_else(|| format!("no column \"{given}\" here; it shows {}", drawn(v).join(", ")))?;
    Ok(json!({ "hidden": name, "columns": drawn(v) }))
}

/// Columns: Show: a column switched on, as its switch in Columns.
pub fn show_column(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let given = cx.text("column").unwrap_or_default();
    let key = col_key(v, given);
    let name = cx.w.show_column_in(v, &key).ok_or_else(|| format!("no column \"{given}\" here (a column of the Log Format, source, or a field the lines hold)"))?;
    Ok(json!({ "shown": name, "columns": drawn(v) }))
}

/// Columns: Show All: "Show all" of Columns.
pub fn show_all_columns(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let n = cx.w.show_all_columns_in(v);
    Ok(json!({ "showed": n, "columns": drawn(v) }))
}

// ----- 5.4 Going to and selecting rows -------------------------------------------

/// What Navigate: Go to Row takes.
pub const GO_TO_ROW: &[Arg] = &[Arg::required("row", ArgKind::Int, "The row (from 0, as read_rows numbers them) to select and bring into sight.")];

/// What Navigate: Select Rows takes.
pub const SELECT_ROWS: &[Arg] = &[
    Arg::required("from", ArgKind::Int, "The first row of the Line Selection (from 0); it becomes the selected line."),
    Arg::optional("to", ArgKind::Int, "The last row (left out: `from` alone)."),
];

/// Navigate: Go to Row: row `row` selected (on screen, scrolled into sight).
pub fn go_to_row(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let len = space_of(v)?.space.len();
    let n = row_arg(cx, "row", len)?;
    cx.show_line(n);
    Ok(json!({ "selected": n }))
}

/// Navigate: Select Rows: on screen, rows `from`..=`to` become the Line
/// Selection (as a Shift-click in the gutter), `from` the selected line.
/// The Line Selection is the window's: on a tab in the background only
/// `from` is selected (`bookmark.create` takes rows itself).
pub fn select_rows(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let len = space_of(v)?.space.len();
    let from = row_arg(cx, "from", len)?;
    let to = if cx.arg("to").is_some() { row_arg(cx, "to", len)? } else { from };
    let (lo, hi) = (from.min(to), from.max(to));
    if !cx.on_screen() {
        cx.show_line(from);
        return Ok(json!({
            "selected": from,
            "lines": 0,
            "message": "a Line Selection is the window's: on a tab not shown only `from` is selected (bookmark.create takes rows)",
        }));
    }
    let m = cx.w.marks;
    m.lines.set((lo..=hi).collect());
    m.anchor.set(Some(from));
    cx.show_line(from);
    Ok(json!({ "selected": from, "lines": hi - lo + 1 }))
}

/// Navigate: Next / Previous Warning: the next Level Marker of a warning,
/// as the status bar's warning count goes to it.
pub fn jump_warning(cx: &Ctx, forward: bool) -> Result<Value, String> {
    crate::palette_ui::jump_marked(cx, crate::file::WARN_MARK, forward)
}

// ----- 5.5 Bookmarks -------------------------------------------------------------

const LIST: Arg = Arg::required("list", ArgKind::Int, "A Bookmarks list by its number (the first is 1; get_state lists them).");

/// What Bookmark: Create takes.
pub const CREATE: &[Arg] = &[
    Arg::required("rows", ArgKind::Ints, "The rows (from 0) to keep: each run of rows next to each other is one Bookmark."),
    Arg::optional("note", ArgKind::Text, "Its note."),
    Arg::optional("list", ArgKind::Int, "The Bookmarks list it goes in (left out: the open one)."),
];

/// What Bookmark: Add Rows takes.
pub const ADD_ROWS: &[Arg] = &[
    Arg::required("bookmark", ArgKind::Int, "The Bookmark's id (get_state with include bookmarks gives them)."),
    Arg::required("rows", ArgKind::Ints, "The rows (from 0) to add to it."),
];

/// What Bookmark: Rename List takes.
pub const RENAME_LIST: &[Arg] = &[LIST, Arg::required("name", ArgKind::Text, "Its new name (at most 40 characters; \"\": its default name again).")];

/// What Bookmark: Close List and Bookmark: Switch List take.
pub const LIST_ARGS: &[Arg] = &[LIST];

/// Argument `list` (or `name`) as a Bookmarks list there is.
fn list_arg(cx: &Ctx, name: &str) -> Result<u32, String> {
    let lists = cx.w.bottom.lists.get_untracked();
    let n = int(cx, name).ok_or_else(|| format!("missing `{name}`"))?;
    u32::try_from(n).ok().filter(|n| lists.contains(n)).ok_or_else(|| format!("there is no Bookmarks list {n}; there are {lists:?}"))
}

/// Bookmark: Create: Bookmarks on rows of the View, made by the agent that
/// asked (its card names it).
pub fn create_bookmark(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let sp = space_of(v)?;
    let rows = rows_arg(cx, "rows", sp.space.len())?;
    let list = if cx.arg("list").is_some() { list_arg(cx, "list")? } else { cx.w.bottom.list.get_untracked() };
    let note = cx.text("note").unwrap_or_default().to_string();
    let mut ids = Vec::new();
    cx.w.change_kept("Bookmarked", |k| ids = k.bookmark_runs(sp.key(), &rows, &note, list, cx.actor.as_deref()));
    Ok(json!({ "bookmarks": ids, "list": list, "rows": rows.len() }))
}

/// Bookmark: Add Rows: rows of the View join a Bookmark of its Log Space.
pub fn add_rows(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let sp = space_of(v)?;
    let id = int(cx, "bookmark").and_then(|n| u64::try_from(n).ok()).ok_or("missing `bookmark`")?;
    let rows = rows_arg(cx, "rows", sp.space.len())?;
    let space = cx.w.marks.kept.with_untracked(|k| k.bookmarks.iter().find(|b| b.id == id).map(|b| b.space)).ok_or_else(|| format!("there is no Bookmark {id}"))?;
    if space != sp.key() {
        return Err(format!("Bookmark {id} is of another Log Space (or File View) than this tab shows"));
    }
    cx.w.add_rows_to_bookmark(id, &rows);
    let len = cx.w.marks.kept.with_untracked(|k| k.bookmarks.iter().find(|b| b.id == id).map_or(0, |b| b.len()));
    Ok(json!({ "bookmark": id, "lines": len }))
}

/// Bookmark: Rename List: a Bookmarks list's name, as typed on its tab.
pub fn rename_list(cx: &Ctx) -> Result<Value, String> {
    let n = list_arg(cx, "list")?;
    let name = crate::bookmarks::rename_list(cx.w, n, cx.text("name").unwrap_or_default());
    Ok(json!({ "list": n, "name": name }))
}

/// Bookmark: Close List: its Bookmarks move to the first list left (its ×), with an Undo.
pub fn close_list(cx: &Ctx) -> Result<Value, String> {
    let w = cx.w;
    let n = list_arg(cx, "list")?;
    let lists = w.bottom.lists.get_untracked();
    if lists.len() < 2 {
        return Err("the last Bookmarks list stays".into());
    }
    let to = lists.iter().copied().find(|&x| x != n).unwrap_or(1);
    let moved = w.marks.kept.with_untracked(|k| k.bookmarks.iter().filter(|b| b.list == n).count());
    crate::bookmarks::close_list(w, n);
    Ok(json!({ "closed": n, "moved": moved, "to": to }))
}

/// Bookmark: Switch List: the Bookmarks list that is open (and that a new
/// Bookmark goes in). On screen the Bottom View shows it, as a press on its tab.
pub fn switch_list(cx: &Ctx) -> Result<Value, String> {
    let n = list_arg(cx, "list")?;
    if cx.on_screen() {
        crate::bookmarks::open_list(cx.w, n);
    } else {
        cx.w.bottom.list.set(n);
    }
    Ok(json!({ "list": n, "name": crate::bookmarks::list_name(cx.w, n) }))
}

// ----- 5.6 Markers and Highlight Rules ---------------------------------------------

/// What Marker: Paint takes.
pub const PAINT: &[Arg] = &[
    Arg::required("row", ArgKind::Int, "The row (from 0)."),
    Arg::required("text", ArgKind::Text, "The text to paint: its first place in the line as stored, letter case as written."),
    Arg::optional("color", ArgKind::OneOf(&SWATCH_NAMES), "Its color (left out: the color used last, or the next one on a Marker already there, as M)."),
];

/// What Marker: Remove takes.
pub const UNPAINT: &[Arg] = &[
    Arg::required("row", ArgKind::Int, "The row (from 0)."),
    Arg::optional("text", ArgKind::Text, "The Markers on this text (its first place in the line) go; left out: every Marker of the row."),
];

/// The bytes of the first place of `text` in row `row` of `sp`, as stored.
fn text_range(sp: &SharedSpace, row: usize, text: &str) -> Result<std::ops::Range<usize>, String> {
    let (raw, _) = sp.space.raw(row).ok_or_else(|| format!("row {row} cannot be read"))?;
    let at = raw.find(text).ok_or_else(|| format!("row {row} has no \"{text}\" (a Marker sits on the line's text as stored)"))?;
    Ok(at..at + text.len())
}

/// Marker: Paint: a Marker on text of a row (M), made by the agent that asked.
pub fn paint_marker(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let sp = space_of(v)?;
    let row = row_arg(cx, "row", sp.space.len())?;
    let text = cx.text("text").unwrap_or_default();
    if text.is_empty() {
        return Err("`text` is empty".into());
    }
    let range = text_range(&sp, row, text)?;
    let swatch = match cx.text("color") {
        Some(c) => Some(SWATCH_NAMES.iter().position(|n| *n == c).ok_or_else(|| format!("there is no color {c}"))?),
        None => None,
    };
    let painted = cx.w.mark_range(sp.key(), row, range.clone(), swatch, cx.actor.as_deref());
    Ok(json!({ "row": row, "from": range.start, "to": range.end, "color": SWATCH_NAMES[painted] }))
}

/// Marker: Remove: the Markers on text of a row (or all of the row) go ("Remove marker").
pub fn remove_marker(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let sp = space_of(v)?;
    let row = row_arg(cx, "row", sp.space.len())?;
    let range = match cx.text("text").filter(|t| !t.is_empty()) {
        Some(t) => text_range(&sp, row, t)?,
        None => 0..usize::MAX,
    };
    let removed = cx.w.remove_markers(sp.key(), row, range);
    Ok(json!({ "row": row, "removed": removed }))
}

const RULE_COLOR: Arg = Arg::optional("color", ArgKind::OneOf(&RULE_COLOR_NAMES), "One of the six swatches of the Highlights panel.");

/// What Highlight: Add Rule takes.
pub const ADD_RULE: &[Arg] = &[
    Arg::required("rule", ArgKind::Text, "The condition as New rule takes it: a column's value (LEVEL = ERROR) or a Search Expression over the line (timeout && payment)."),
    Arg::optional("color", ArgKind::OneOf(&RULE_COLOR_NAMES), "One of the six swatches (left out: New rule's color, as the panel gives it)."),
];

/// What Highlight: Edit Rule takes.
pub const EDIT_RULE: &[Arg] = &[
    Arg::required("id", ArgKind::Int, "The rule's id (get_state with include highlight_rules gives them)."),
    Arg::optional("rule", ArgKind::Text, "Its new condition, as New rule takes it."),
    RULE_COLOR,
    Arg::optional("on", ArgKind::Bool, "Switched on (true) or off without being removed (false)."),
];

/// What Highlight: Remove Rule takes.
pub const REMOVE_RULE: &[Arg] = &[Arg::required("id", ArgKind::Int, "The rule's id.")];

/// Argument `color` as a rule swatch in the Theme in use.
fn rule_color(cx: &Ctx) -> Result<Option<u32>, String> {
    let Some(name) = cx.text("color") else { return Ok(None) };
    let i = RULE_COLOR_NAMES.iter().position(|n| *n == name).ok_or_else(|| format!("there is no swatch {name}"))?;
    Ok(Some(rule_colors()[i]))
}

/// The Filter columns a rule is read against: the View's (the window's when
/// the View is the user's while an Agent Tab shows).
fn rule_columns(cx: &Ctx) -> Vec<ColInfo> {
    cx.tab_view().map(|v| v.columns.get_untracked()).unwrap_or_else(|_| cx.w.fh.columns.get_untracked())
}

/// Argument `id` as a Highlight Rule there is.
fn rule_id(cx: &Ctx) -> Result<u64, String> {
    let id = int(cx, "id").and_then(|n| u64::try_from(n).ok()).ok_or("missing `id`")?;
    if !cx.w.fh.rules.with_untracked(|v| v.iter().any(|r| r.id == id)) {
        return Err(format!("there is no Highlight Rule {id}"));
    }
    Ok(id)
}

/// Highlight Rule `id` as an agent reads it.
fn rule_json(cx: &Ctx, id: u64) -> Value {
    let colors = rule_colors();
    cx.w.fh.rules.with_untracked(|v| {
        v.iter().find(|r| r.id == id).map_or(Value::Null, |r| {
            json!({
                "id": r.id,
                "rule": r.text,
                "color": colors.iter().position(|c| *c == r.color).map(|i| RULE_COLOR_NAMES[i]),
                "on": r.on,
            })
        })
    })
}

/// Highlight: Add Rule: New rule with its condition typed (the Project's list).
pub fn add_rule(cx: &Ctx) -> Result<Value, String> {
    let color = rule_color(cx)?;
    let id = cx.w.fh.push_rule(cx.text("rule").unwrap_or_default(), color, &rule_columns(cx))?;
    Ok(rule_json(cx, id))
}

/// Highlight: Edit Rule: its condition edited in place, its swatch, its switch.
pub fn edit_rule(cx: &Ctx) -> Result<Value, String> {
    let (w, fh) = (cx.w, cx.w.fh);
    let id = rule_id(cx)?;
    let color = rule_color(cx)?;
    let on = cx.flag("on");
    let typed = cx.text("rule");
    if typed.is_none() && color.is_none() && on.is_none() {
        return Err("give `rule`, `color` or `on`".into());
    }
    if let Some(t) = typed {
        fh.edit_rule(w, id, t, &rule_columns(cx))?;
    }
    if let Some(c) = color {
        fh.set_rule_color(w, id, c);
    }
    if let Some(on) = on {
        if fh.rules.with_untracked(|v| v.iter().any(|r| r.id == id && r.on != on)) {
            fh.flip_rule(id);
        }
    }
    Ok(rule_json(cx, id))
}

/// Highlight: Remove Rule: its ×, with an Undo.
pub fn remove_rule(cx: &Ctx) -> Result<Value, String> {
    let id = rule_id(cx)?;
    cx.w.fh.remove_rule(cx.w, id);
    Ok(json!({ "removed": id }))
}

// ----- 5.7 Focus Tabs -------------------------------------------------------------

/// What Focus Tab: Open takes.
pub const OPEN_TAB: &[Arg] = &[
    Arg::optional("find", ArgKind::Text, "Its Focus Find (left out: empty)."),
    Arg::optional("regex", ArgKind::Bool, "true: the Focus Find is a regex."),
    Arg::optional("find_filter", ArgKind::Bool, "true: its Find Filter is on (it lists only the lines its Focus Find finds)."),
];

/// What Focus Tab: Close takes.
pub const CLOSE_TAB: &[Arg] = &[Arg::optional("tab", ArgKind::Int, "The tab by its number (Focus Tab N); left out: the open one.")];

/// What Focus Tab: Switch takes.
pub const SWITCH_TAB: &[Arg] = &[Arg::required("tab", ArgKind::Int, "The tab to open, by its number (Focus Tab N).")];

/// The Focus Tabs of the View of `cx`, and the place of the open one.
fn focus_tabs(cx: &Ctx) -> Result<(Vec<FTab>, usize), String> {
    if cx.on_screen() {
        let fp = cx.w.fp;
        return Ok((fp.tabs.get_untracked(), fp.active.get_untracked()));
    }
    let v = cx.tab_view()?;
    Ok((v.focus_tabs.get_untracked(), v.focus_active.get_untracked()))
}

/// The Focus Tabs of the View of `cx` as an agent reads them: their numbers and the open one's.
fn tabs_json(cx: &Ctx) -> Value {
    let Ok((tabs, at)) = focus_tabs(cx) else { return Value::Null };
    json!({ "tabs": tabs.iter().map(|t| t.number).collect::<Vec<_>>(), "open": tabs.get(at).map(|t| t.number) })
}

/// The place among the View's Focus Tabs of the one numbered `tab`.
fn tab_place(cx: &Ctx, tab: i64) -> Result<usize, String> {
    let (tabs, _) = focus_tabs(cx)?;
    tabs.iter().position(|t| i64::from(t.number) == tab).ok_or_else(|| format!("there is no Focus Tab {tab}; there are {:?}", tabs.iter().map(|t| t.number).collect::<Vec<_>>()))
}

/// Focus Tab: Open: a new Focus Tab (+), opened, with its Focus Find and
/// Find Filter. On screen the Bottom View shows it, as + does.
pub fn open_focus_tab(cx: &Ctx) -> Result<Value, String> {
    let find = cx.text("find").unwrap_or_default().to_string();
    let (find_regex, find_filter) = (cx.flag("regex").unwrap_or(false), cx.flag("find_filter").unwrap_or(false));
    let make = move |number| FTab { number, find, find_regex, find_filter };
    let number = if cx.on_screen() {
        let w = cx.w;
        let number = w.fp.tabs.with_untracked(|v| crate::focus_pane::next_number(&v.iter().map(|t| t.number).collect::<Vec<_>>()));
        crate::focus_pane::add_tab(w, make);
        number
    } else {
        crate::focus_pane::add_view_tab(cx.tab_view()?, make)
    };
    let mut out = tabs_json(cx);
    out["tab"] = json!(number);
    Ok(out)
}

/// Focus Tab: Close: a Focus Tab closed (the last one stays).
pub fn close_focus_tab(cx: &Ctx) -> Result<Value, String> {
    let (tabs, at) = focus_tabs(cx)?;
    let i = match int(cx, "tab") {
        Some(n) => tab_place(cx, n)?,
        None => at,
    };
    if tabs.len() <= 1 {
        return Err("the last Focus Tab stays".into());
    }
    let number = tabs.get(i).map(|t| t.number);
    if cx.on_screen() {
        crate::focus_pane::close_tab(cx.w, i);
    } else {
        crate::focus_pane::close_view_tab(cx.tab_view()?, i);
    }
    let mut out = tabs_json(cx);
    out["closed"] = json!(number);
    Ok(out)
}

/// Focus Tab: Switch: another Focus Tab is the open one (its Focus Find
/// and Find Filter apply; Search and the Filter are the Log Space's).
pub fn switch_focus_tab(cx: &Ctx) -> Result<Value, String> {
    let i = tab_place(cx, int(cx, "tab").ok_or("missing `tab`")?)?;
    if cx.on_screen() {
        crate::focus_pane::switch_tab(cx.w, i);
    } else {
        cx.tab_view()?.focus_active.set(i);
    }
    Ok(tabs_json(cx))
}
