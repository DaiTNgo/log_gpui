//! The tool `get_state` (openspec `agent-group-mcp`, task 7.6): what the
//! window has open, and one View in full (`target`: an Agent Tab, or
//! `user`, the tab the user is looking at). `include` adds the big parts:
//! `bookmarks`, `highlight_rules`, `settings`, `log_formats`. Reads
//! untracked on the UI thread; changes nothing. No Sign-in Prompt answer,
//! password, token, key file or Server id is ever in it.

use crate::agent_group::group_color;
use crate::hl_template::{AUTO_DETECT_KEY, FormatKey};
use crate::hl_template_store as templates;
use crate::mcp::target::{Who, enter, resolve, tab_id};
use crate::prefs::{self, Kind as PrefKind, MCP_CONTROL, MCP_DEVICES, MCP_SERVER};
use crate::saved::SpaceKind;
use crate::state::{Cols, GroupId, LeftPanel, Page, Panel, TabView, ViewId, Ws};
use log_core::filter::FilterPass;
use serde_json::{Value, json};

pub const GET_STATE_DESC: &str = "What the log_nsh window has open: every Log Space (id, name, static or live, `row_order` (`received`, `time`, `file` or `auto`: whether the rows `read_rows` gives are in the order lines came, by time, file after file, or by time with rotated files in sequence), its files with paths, whether a tab has read it, `made_by` when an agent made it), the user's tabs in order and the one shown (or the page shown, such as Settings), the Agent Groups with their Agent Tabs (yours marked `mine` when you send `group`), each tab with `watch` (on Watch: it reads new lines while not shown; at most 3 tabs), the docks and panels, the status bar's note, the Devices (name, connection type, connected or not, `agents` whether agents may use it, and the open `tabs` of a connected Browser) and the three permission switches. `view`: the View of `target` (one of your Agent Tab ids, or \"user\" for the tab the user is looking at, the default): rows, rows passing its Filter, Search with Regex and Matches, Filter (each column's Show and Hide values) and Time Range, columns shown and hidden, the selected row, Focus Tabs with Focus Find and Find Filter, Follow and Pause (live); none while the user looks at a page. `include` adds: \"bookmarks\" (Bookmarks lists with their rows and who made each), \"highlight_rules\" (the Highlight Rules of `target` in force, with the Highlight Template it follows and whether it was edited away from it), \"settings\" (every setting and its value), \"log_formats\" (each Log Format and Auto-detect with the names and ★ of its Highlight Templates, read only). Changes nothing.";

/// What `include` may name.
pub const INCLUDES: &[&str] = &["bookmarks", "highlight_rules", "settings", "log_formats"];

/// Arguments of `get_state`.
#[derive(Default, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct GetState {
    /// The View to give in full: one of your Agent Tab ids, or "user" (default) for the tab the user is looking at.
    #[serde(default)]
    pub target: Option<String>,
    /// Your group's code (from open_group): your group is marked `mine`.
    #[serde(default)]
    pub group: Option<String>,
    /// Big parts to add: "bookmarks", "highlight_rules", "settings", "log_formats".
    #[serde(default)]
    pub include: Option<Vec<String>>,
}

pub async fn get_state(ui: &crate::mcp::bridge::WsHandle, a: GetState, who: &Who) -> Result<Value, String> {
    let include: Vec<String> = a.include.clone().unwrap_or_default().into_iter().map(|s| s.trim().to_ascii_lowercase()).collect();
    if let Some(bad) = include.iter().find(|i| !INCLUDES.contains(&i.as_str())) {
        return Err(format!("`include` \"{bad}\": use any of {}", INCLUDES.join(", ")));
    }
    let _busy = enter(ui, a.group.clone(), a.target.clone(), who).await?;
    ui.on_ui(move |w| nsh_core::prelude::untracked(|| state_of(w, a, &include))).await.map_err(|e| e.to_string())?
}

fn kind(k: SpaceKind) -> &'static str {
    match k {
        SpaceKind::Static => "static",
        SpaceKind::Live => "live",
    }
}

fn page_json(p: &Page) -> Value {
    let (kind, name) = match p {
        Page::Settings => ("settings", None),
        Page::LogFormat(n) => ("log_format", Some(n.clone())),
        Page::Device(n) => ("device", Some(n.clone())),
        Page::Command(n) => ("command", Some(n.clone())),
        Page::Compare(id) => ("compare", Some(id.to_string())),
    };
    json!({ "kind": kind, "name": name, "title": p.label() })
}

/// How many rows pass View `v`'s Filter and Time Range, once worked out
/// for the rows it shows now (None: still being worked out, or no rows).
pub fn passing_count(v: &TabView) -> Option<usize> {
    let key = v.file.with_untracked(|f| f.as_ref().map(|f| f.key()))?;
    v.passing.with_untracked(|p| {
        p.as_ref().filter(|p| p.space == key).map(|p| match &p.rows {
            FilterPass::All { rows } => *rows,
            FilterPass::Rows(r) => r.len(),
        })
    })
}

/// `get_state`, on the UI thread (untracked): changes nothing.
fn state_of(w: Ws, a: GetState, include: &[String]) -> Result<Value, String> {
    let page = w.page.get_untracked();
    // The View of `target` (default: the user's), and the caller's group.
    let target = a.target.as_deref().map(str::trim).filter(|t| !t.is_empty()).unwrap_or(crate::mcp::target::USER);
    let on = resolve(w, Some(target), a.group.as_deref(), false)?;
    let mine: Option<GroupId> = crate::mcp::target::group_of(w, a.group.as_deref())?;
    let spaces: Vec<Value> = w.spaces.with_untracked(|v| {
        v.iter()
            .map(|e| {
                let files: Vec<Value> = match &e.loaded {
                    Some(sp) => sp.files.iter().map(|f| json!({ "name": f.name, "path": f.path.display().to_string(), "missing": f.missing })).collect(),
                    None => e
                        .sources
                        .iter()
                        .enumerate()
                        .map(|(i, s)| json!({ "name": e.names.get(i).cloned().unwrap_or_default(), "path": s.label() }))
                        .collect(),
                };
                json!({ "id": e.id, "name": e.name, "kind": kind(e.kind), "row_order": e.row_order().name(), "files": files, "loaded": e.loaded.is_some(), "made_by": e.made_by })
            })
            .collect()
    });
    let file_name = |id: u64, part: Option<usize>| -> Option<String> {
        let i = part?;
        w.spaces.with_untracked(|v| {
            let e = v.iter().find(|e| e.id == id)?;
            e.loaded.as_ref().and_then(|sp| sp.files.get(i).map(|f| f.name.clone())).or_else(|| e.names.get(i).cloned())
        })
    };
    let all_tabs = w.tabs.get_untracked();
    let shown_i = if page.is_none() { w.shown_tab() } else { None };
    // The user's tabs: their place among the user's tabs (`tab`).
    let tabs: Vec<Value> = all_tabs
        .iter()
        .enumerate()
        .filter(|(_, t)| t.is_user())
        .map(|(i, t)| json!({ "space": t.space, "file": file_name(t.space, t.part), "pinned": t.pinned, "shown": shown_i == Some(i), "watch": t.watch }))
        .collect();
    let groups: Vec<Value> = w.groups.list.with_untracked(|v| {
        v.iter()
            .map(|g| {
                let gtabs: Vec<Value> = all_tabs
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.group == Some(g.id))
                    .map(|(i, t)| {
                        let rows = w.view(t.view).and_then(|v| v.file.with_untracked(|f| f.as_ref().map(|f| f.space.len())));
                        json!({ "tab": tab_id(t.view), "space": t.space, "file": file_name(t.space, t.part), "rows": rows, "shown": shown_i == Some(i), "watch": t.watch })
                    })
                    .collect();
                // The code is never given: only its own client holds it.
                json!({
                    "name": g.name,
                    "mine": mine == Some(g.id),
                    "color": crate::kit::css_hex(group_color(g.color)),
                    "follow": g.follow,
                    "busy": g.busy > 0,
                    "open": g.open,
                    "tabs": gtabs,
                })
            })
            .collect()
    });
    let pages: Vec<Value> = w.pages.with_untracked(|v| v.iter().map(page_json).collect());
    let shown = match &page {
        Some(p) => json!({ "kind": "page", "page": page_json(p) }),
        None => match shown_i.and_then(|i| all_tabs.get(i).map(|t| (i, *t))) {
            Some((_, t)) if !t.is_user() => json!({ "kind": "agent_tab", "tab": tab_id(t.view), "space": t.space }),
            Some((i, t)) => json!({ "kind": "log", "tab": all_tabs[..i].iter().filter(|t| t.is_user()).count(), "space": t.space }),
            None => json!({ "kind": "none" }),
        },
    };
    // The View of `target`: none for the user while a page shows.
    let view = if on.user && page.is_some() { None } else { w.view(on.view).and_then(|v| view_of(w, &v)) };
    let left = w.left.get_untracked().map(|l| match l {
        LeftPanel::Spaces => "log_spaces",
        LeftPanel::Devices => "devices",
        LeftPanel::Commands => "commands",
    });
    let panel = match w.panel.get_untracked() {
        Panel::Filter => "filter",
        Panel::Highlights => "highlights",
        Panel::Columns => "columns",
    };
    let bottom_tab = crate::bottom::open_group(w).map_or_else(String::new, |k| format!("{k:?}").to_ascii_lowercase());
    let mut out = json!({
        "spaces": spaces,
        "tabs": tabs,
        "groups": groups,
        "pages": pages,
        "shown": shown,
        "target": if on.user { "user".to_string() } else { tab_id(on.view) },
        // `space` is kept for the clients of the first MCP Server.
        "space": view,
        "docks": {
            "left": left,
            "right": { "open": w.side.get_untracked(), "panel": panel },
            "bottom": { "open": w.focus_open.get_untracked(), "tab": bottom_tab },
            "palette_open": w.palette.open.get_untracked(),
            "picker_open": w.pk.open.get_untracked(),
        },
        "status_bar": {
            "text": crate::status_bar::state_label(w),
            // Reading files: "Opening 3 files…" (none when done).
            "progress": w.status.with_untracked(|s| (!s.is_empty() && s != "No Log Space").then(|| s.clone())),
            "note": w.toast.with_untracked(|t| t.as_ref().map(|t| t.text.clone())),
        },
        "devices": devices(w),
        "permissions": w.set.prefs.with_untracked(|p| json!({
            "mcp_server": p.switch(MCP_SERVER),
            "allow_control": p.switch(MCP_CONTROL),
            "allow_devices": p.switch(MCP_DEVICES) && p.switch(MCP_CONTROL),
        })),
    });
    out["view"] = out["space"].clone();
    for i in include {
        match i.as_str() {
            "bookmarks" => out["bookmarks"] = bookmarks(w),
            "highlight_rules" => out["highlight_rules"] = highlight_rules(w, on.view, on.user),
            "settings" => out["settings"] = settings(w),
            "log_formats" => out["log_formats"] = log_formats(),
            _ => {}
        }
    }
    Ok(out)
}

/// One View in full: what it shows and how.
fn view_of(w: Ws, v: &TabView) -> Option<Value> {
    let sp = v.file.get_untracked()?;
    let (name, kind_of) = w.spaces.with_untracked(|s| s.iter().find(|e| e.id == sp.id).map(|e| (e.name.clone(), e.kind)).unwrap_or_default());
    let query = v.query.get_untracked();
    let search = (!query.trim().is_empty()).then(|| {
        let (compiled, matches) = v.found.with_untracked(|m| (m.compiled.is_some(), m.rows.len()));
        json!({
            "query": query,
            "regex": v.regex.get_untracked(),
            "matches": compiled.then_some(matches),
            "searching": v.pending.get_untracked(),
            "error": v.search_error.with_untracked(|e| e.as_ref().map(|e| e.message.clone())),
        })
    });
    let f = v.filter.get_untracked();
    let columns: Vec<Value> = f
        .columns
        .iter()
        .filter(|c| !c.condition.values.is_empty() || !c.condition.custom.is_empty() || !c.hidden.is_empty() || !c.hidden_custom.is_empty())
        .map(|c| {
            json!({
                "column": c.condition.column,
                "show": c.condition.values,
                "show_containing": c.condition.custom,
                "hide": c.hidden,
                "hide_containing": c.hidden_custom,
            })
        })
        .collect();
    let (from, to) = (v.time_from.get_untracked(), v.time_to.get_untracked());
    let time_range = (!from.trim().is_empty() || !to.trim().is_empty()).then(|| json!({ "from": from, "to": to }));
    let fields = sp.space.reading.fields.clone();
    let merged = sp.space.is_merged();
    let cols: Cols = v.cols.get_untracked();
    let det = v.det_cols.get_untracked();
    let shown_cols: Vec<String> = cols.layout(&fields, merged, &det).iter().map(|c| c.name()).collect();
    let hidden_cols: Vec<String> = Cols::listed(&fields, merged)
        .into_iter()
        .filter(|c| !cols.layout(&fields, merged, &det).contains(c))
        .map(|c| c.name())
        .collect();
    let active = v.focus_active.get_untracked();
    let focus: Vec<Value> = v
        .focus_tabs
        .get_untracked()
        .iter()
        .enumerate()
        .map(|(i, t)| json!({ "number": t.number, "find": t.find, "regex": t.find_regex, "find_filter": t.find_filter, "open": i == active }))
        .collect();
    let mut out = json!({
        "id": sp.id,
        "name": name,
        "kind": kind(kind_of),
        "file": sp.part.and_then(|i| sp.space.files.get(i).map(|f| f.name.clone())),
        "rows": sp.space.len(),
        "passing": passing_count(v),
        "search": search,
        "filter": {
            "applied": f.is_applied(),
            "paused": f.paused,
            "columns": columns,
            "time_range": time_range,
        },
        "columns": { "shown": shown_cols, "hidden": hidden_cols },
        "selected_row": v.selected.get_untracked(),
        "focus_tabs": focus,
    });
    if kind_of == SpaceKind::Live {
        let paused = w.live.info.with_untracked(|m| m.get(&sp.id).map(|i| i.paused.is_some()));
        // Follow is the window's: what the user's view does.
        if v.id == ViewId::USER {
            out["follow"] = json!(w.live.at_end.get_untracked());
        }
        out["paused"] = json!(paused.unwrap_or(false));
    }
    Some(out)
}

/// The Devices: never a password, an answer, a key file or a Server id.
fn devices(w: Ws) -> Value {
    let list = w.dev.list.get_untracked();
    let rt = w.dev.rt.get_untracked();
    Value::Array(
        list.iter()
            .map(|d| {
                let r = rt.get(&d.name);
                let conn = match r.map(|r| r.conn).unwrap_or_default() {
                    crate::devices::Conn::Off => "off",
                    crate::devices::Conn::Connecting => "connecting",
                    crate::devices::Conn::On => "connected",
                    crate::devices::Conn::Lost => "lost",
                };
                let transfers: Vec<Value> = r
                    .map(|r| r.transfers.iter().filter(|t| !t.editing && (!t.finished || t.error.is_some())).map(|t| json!({ "what": t.what, "up": t.up, "done": t.done, "total": t.total, "finished": t.finished, "error": t.error })).collect())
                    .unwrap_or_default();
                let mut out = json!({
                    "name": d.name,
                    "connection_type": d.kind.label(),
                    "host": d.host,
                    "tags": d.tags,
                    "connection": conn,
                    "asks_user": r.is_some_and(|r| r.ask.is_some() || r.host_key.is_some()),
                    "error": r.map(|r| r.error.clone()).filter(|e| !e.is_empty()),
                    "agents": d.agents,
                    "transfers": transfers,
                });
                // A connected Device Browser: its open tabs, to follow by URL (`devices.follow_browser`).
                if d.kind == crate::device::Kind::Browser {
                    let tabs: Vec<Value> = r
                        .and_then(|r| r.browser.state.as_ref())
                        .map(|s| s.tabs.iter().map(|t| json!({ "title": t.title, "url": t.url, "worker": t.kind.is_worker() })).collect())
                        .unwrap_or_default();
                    out["tabs"] = Value::Array(tabs);
                }
                out
            })
            .collect(),
    )
}

/// Every Bookmarks list: its cards with their rows and who made each.
fn bookmarks(w: Ws) -> Value {
    let kept = w.marks.kept.get_untracked();
    let mut lists: Vec<u32> = kept.bookmarks.iter().map(|b| b.list).collect();
    lists.sort_unstable();
    lists.dedup();
    Value::Array(
        lists
            .into_iter()
            .map(|l| {
                let cards: Vec<Value> = kept
                    .bookmarks
                    .iter()
                    .filter(|b| b.list == l)
                    .map(|b| {
                        let space = w.name_of(b.space);
                        let sp = w.loaded_space_untracked(b.space);
                        // Each row with where it comes from (its Source File and line), once read.
                        let rows: Vec<Value> = b
                            .rows
                            .iter()
                            .map(|&n| match sp.as_ref().and_then(|sp| sp.space.at(n).map(|(f, line)| (sp.space.files.get(f).map(|x| x.name.clone()), line))) {
                                Some((source, line)) => json!({ "row": n, "source": source, "line": line + 1 }),
                                None => json!({ "row": n }),
                            })
                            .collect();
                        json!({ "id": b.id, "space": b.space, "space_name": space, "rows": rows, "gone": b.gone.len(), "note": b.note, "by": b.by.clone().unwrap_or_else(|| "user".into()) })
                    })
                    .collect();
                json!({ "list": l, "bookmarks": cards })
            })
            .collect(),
    )
}

/// The Highlight Rules of the View of `target` (an Agent Tab's own, or the
/// user's Log Space's): the list in force, the Highlight Template it follows
/// or was copied from (read only: no tool changes a Template), and whether
/// it left the Template (`edited`, the title's ●).
fn highlight_rules(w: Ws, view: ViewId, user: bool) -> Value {
    let target = if user { "user".to_string() } else { tab_id(view) };
    let Some(h) = w.highlights_of(view) else {
        return json!({ "target": target, "template": null, "following": false, "edited": false, "template_changed": false, "rules": [] });
    };
    templates::with(|s| {
        let head = h.header(s);
        let rules: Vec<Value> = h
            .effective_now(s)
            .iter()
            .map(|r| {
                let kind = match &r.kind {
                    crate::filter_hl::RuleKind::Column(_) => "column",
                    crate::filter_hl::RuleKind::Expr(_) => "expression",
                };
                json!({ "id": r.id, "rule": r.text, "kind": kind, "color": crate::kit::css_hex(r.color), "on": r.on })
            })
            .collect();
        json!({
            "target": target,
            // The Template followed (`following`) or the one an own list was copied from.
            "template": h.linked_template().map(|id| json!({ "id": id, "name": head.name, "gone": head.gone })),
            "following": h.is_following(),
            "edited": head.edited,
            "template_changed": h.changed_notice(s).is_some(),
            "rules": rules,
        })
    })
}

/// Every setting with its value now (the Agents page's too: read only).
fn settings(w: Ws) -> Value {
    w.set.prefs.with_untracked(|p| {
        Value::Array(
            prefs::DEFS
                .iter()
                .map(|d| {
                    let value = match d.kind {
                        PrefKind::Switch(_) => json!(p.switch(d.key)),
                        PrefKind::Number { .. } => json!(p.number(d.key)),
                        PrefKind::Choice { .. } | PrefKind::Theme | PrefKind::Text { .. } | PrefKind::Folder { .. } | PrefKind::Path { .. } | PrefKind::Command { .. } => json!(p.choice(d.key)),
                    };
                    let mut o = json!({ "key": d.key, "label": d.label, "page": format!("{:?}", d.page).to_ascii_lowercase(), "value": value });
                    if crate::mcp::gate::blocked_pref(d.key) {
                        o["user_only"] = Value::Bool(true);
                    }
                    if let PrefKind::Choice { opts, .. } = d.kind {
                        o["choices"] = json!(opts.iter().map(|o| o.0).collect::<Vec<_>>());
                    }
                    o
                })
                .collect(),
        )
    })
}

/// Every Log Format with the names of its Highlight Templates and which is
/// the ★, then Auto-detect (which keeps Templates too). Read only.
fn log_formats() -> Value {
    templates::with(|s| {
        let of = |key: &FormatKey| {
            let default = s.default_id(key);
            let list: Vec<Value> = s
                .templates(key)
                .iter()
                .map(|t| {
                    let rules: Vec<Value> = t.rules.iter().map(|r| json!({ "id": r.id, "rule": r.text, "color": r.color.name() })).collect();
                    json!({ "id": t.id, "name": t.name, "default": default == Some(t.id), "rev": t.rev, "rules": rules })
                })
                .collect();
            json!({ "default": default, "templates": list })
        };
        let mut out: Vec<Value> = crate::formats::library()
            .iter()
            .map(|f| json!({ "id": f.id, "name": f.name, "template": f.template, "globs": f.globs, "highlight_templates": of(&FormatKey::Format(f.id.clone())) }))
            .collect();
        out.push(json!({ "id": AUTO_DETECT_KEY, "name": "Auto-detect", "auto_detect": true, "highlight_templates": of(&FormatKey::AutoDetect) }));
        Value::Array(out)
    })
}
