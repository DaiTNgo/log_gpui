# MCP Server: findings of tasks 1.1 and 1.2 (openspec add-mcp-server)

For the agents writing the server, tools, prefs and settings page.

## 1.2 Protocol crate: `rmcp` (no fallback needed)

- `rmcp = "=3.13.0"` (latest on crates.io, 2026-12-09), `default-features = false`,
  features `["server", "macros", "transport-streamable-http-server"]`.
  `transport-streamable-http-server` pulls `transport-streamable-http-server-session`
  + `server-side-http` + `tower` (a `tower_service::Service`); it has no HTTP
  server of its own, so:
- `axum = "0.8"` (0.8.9), `default-features = false`, features `["http1", "tokio"]`
  (gives `axum::serve`, `Router::route_service`, `middleware::from_fn`).
- `getrandom = "0.4"` (0.4.4, already in the lock via russh/crypto-bigint) for the token.
  0.4 API: `getrandom::fill(&mut [u8; 32])`.
- tokio stays `=1.54.1` (feature `time` added for `tokio::time::timeout`).
- `cargo tree -d`: no new duplicate versions; every crate rmcp/axum added
  (hyper 1.13, hyper-util, tower 0.5, schemars 1.2, darling 0.24, matchit,
  sse-stream, tokio-stream, ...) is there once. All dups listed are pre-existing.
- Proven end to end with a throwaway example (not committed): 401 without
  token, 403 with `Origin`, then `initialize`, `tools/list` (schema generated
  from the args struct and its doc comments) and `tools/call` all 200 with
  `application/json` bodies.

### Mounting, with the auth / Origin check in front

```rust
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager};
let config = StreamableHttpServerConfig::default()
    .with_legacy_session_mode(false)   // stateless: no Mcp-Session-Id to keep
    .with_json_response(true)          // plain JSON replies, no SSE for simple tools
    .with_sse_keep_alive(None)
    .with_cancellation_token(ct.child_token());
let mcp = StreamableHttpService::new(move || Ok(Tools::new(ui.clone())),
                                     Arc::new(LocalSessionManager::default()), config);
let app = axum::Router::new().route_service("/mcp", mcp)
    .layer(axum::middleware::from_fn(move |req: Request, next: Next| {
        let token = token.clone();
        async move {
            if req.headers().contains_key(header::ORIGIN) { return StatusCode::FORBIDDEN.into_response() }
            let ok = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer ")).is_some_and(|t| ct_eq(t.as_bytes(), token.as_bytes()));
            if !ok { return StatusCode::UNAUTHORIZED.into_response() }
            next.run(req).await
        }}));
let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?; // Err = port taken
tokio::spawn(axum::serve(listener, app).with_graceful_shutdown(ct.cancelled_owned()).into_future());
```

- The default `allowed_hosts` is `localhost`, `127.0.0.1`, `::1` (DNS-rebinding
  check, keep it). rmcp's own Origin check (`enforce_origin_validation()`)
  exists, but our middleware answers 403 first as the spec wants.
- Tools: `#[tool_router] impl Tools { #[tool(description = "...")] async fn read_rows(&self, Parameters(a): Parameters<ReadRows>) -> Result<CallToolResult, rmcp::ErrorData> }`
  and `#[tool_handler(router = self.tool_router)] impl ServerHandler for Tools {}`
  with a field `tool_router: ToolRouter<Self>` set to `Self::tool_router()`.
  Args derive `serde::Deserialize, rmcp::schemars::JsonSchema`. A tool may
  return `String`, `Json<T>` or `Result<CallToolResult, _>`. Override
  `get_info` for the server name/instructions (the default name is "rmcp").
  `run_command` can be left out of `tools/list` with a second router or by
  filtering in a hand-written `list_tools`.

## 1.1 Bridge onto the UI thread: `spawn` + `recv().await`

nsh's executor is woken from any thread (`nsh_core::element::task`: a task's
waker calls the engine's notify), in the app and in nsh-testing's headless
engine (which runs on its own thread with a real clock). So the UI side is a
task awaiting the channel, not a `set_interval` poll.

Measured in `tests/mcp_bridge.rs` (headless, 40 sequential round trips from a
tokio thread, sends not in step with the tick):

| UI side | p50 | p95 | max |
|---|---|---|---|
| (a) `set_interval(150 ms)` + `try_recv` (Live's pump) | ~120 ms | ~140 ms | ~149 ms |
| (b) `spawn(async { rx.recv().await })` | 0.03-0.11 ms | 0.05-2.5 ms | 0.07-5.5 ms |
| `bridge::on_ui` (= (b)) | 0.03 ms | 2 ms | 6 ms |

(three runs; (b)'s spread is machine load: other builds were running.) Both
run every job on the engine thread (checked by thread id). (b) also avoids
waking the UI every tick while the server is idle.

`src/mcp/bridge.rs`:

- `bridge::start(w: Ws) -> WsBridge` (crate-only; runs under `w.root`),
  `bridge::start_with<C: Copy + 'static>(cx: C) -> Bridge<C>` (tests).
- `Bridge::handle(&self) -> UiHandle<C>` (`Clone + Send + Sync`); dropping the
  `Bridge` or `Bridge::stop(self)` cancels the task and closes the channel:
  waiting and later calls get `BridgeError::Stopped`. Keep the `Bridge` on the
  UI side only while the server is on.
- `UiHandle::on_ui(&self, job: impl FnOnce(C) -> T + Send + 'static) -> Result<T, BridgeError>`
  (5 s, `UI_TIMEOUT`), `on_ui_within(timeout, job)`, `is_stopped()`.
- `BridgeError::{Stopped, Timeout, Panicked}` (Display gives a tool error text).
  A panicking job is caught; the bridge goes on. A job whose caller already
  timed out is skipped.
- Jobs must be short (read signals, take `Arc<Space>`, run a Command); do the
  row reading / scanning in `tokio::task::spawn_blocking` on the tokio side.

# Agent Tabs' Views: findings of tasks 1.1 and 1.2 (openspec agent-group-mcp)

Read 2026-12-14, before the per-tab View (tasks 2.1–2.7), and what that
step then did. For the agents on the Agent Group UI and on Commands with a
`Ctx` (tasks 3, 4).

## 1.1 Inspector, `view_nav`, scrolling a View not on screen

- **Inspector keeps nothing per tab.** `inspector.rs` reads `w.file` and
  `w.selected` (the shown view) in memos/effects made where it is drawn
  (`body`'s `block` memo and `seen` signal, `time_band`'s `looked`); its
  only setting, Pretty, is a pref (`set.prefs`, window-wide). Showing
  another View redraws it from `file`/`selected`: nothing to move into a View.
- **`view_nav.rs`** (Next/Previous Bookmark, Break) reads `w.file`,
  `w.selected` untracked and ends in `w.show_line(n)`. Bookmarks are the
  Log Space's (`marks.kept`, by `SharedSpace::key`), shared by every View;
  Breaks are the Live Log Space's (`live::shown`). To run on an Agent Tab it
  needs the View's `file`/`selected` and, instead of `show_line`, only
  `view.selected.set(..)` (task 4.3).
- **`list.scroll_to_index` on a list not mounted is safe**: `ElementRef::send`
  goes through `reach`, which does nothing while the ref has no node
  (`node == 0`) or executor (nsh-core 0.9.0 `element/element_ref.rs`).
  But `w.list` is the *window's* list: calling `w.show_line` for an Agent Tab
  would scroll the user's rows. Call sites: `state.rs` (`show_line`,
  `activate`, `show_view`), `grid.rs:248` (gutter click from the pane),
  `focus_pane.rs` (`fp.list`, two). An Agent Tab sets only its `selected`;
  `Ws::show_view` scrolls to it when the tab shows.

## 1.2 Where the per-view state is read and written

Before this step every one of these was one signal of the window, holding
the shown tab's value only (`ViewState::capture`/`apply` on a tab switch).

- `w.query` / `w.regex`: `search.rs` (effect, `position`), `view_bar.rs`
  (field, colors), `history.rs` (note, put back), `focus_pane.rs` (bookmark
  note), `bottom/mod.rs:200` (auto-show), `more_cmds.rs` (Regex command),
  `mcp/tools.rs` (`get_state`), `diagnostics.rs` (redaction), `saved.rs`.
- `w.selected`: `grid.rs` (gutter, rows), `inspector.rs` (6), `marks.rs`
  (B, M targets), `view_nav.rs`, `search.rs::step`, `focus_pane.rs` (scroll
  the pane, clicks), `palette_ui.rs` (Go to line), `live/mod.rs` (Clear),
  `mcp/cmds.rs` (tests), `mcp/tools.rs`, `state.rs` (`show_line`, Undo).
- `w.fh.filter`, `w.time_from`/`time_to`: `filter_hl.rs` (effects, edit,
  Clear all, describe), `right_dock.rs` (Filter panel), `focus_pane.rs`
  (note), `bottom/mod.rs`, `state.rs` (Undo::Filter), `saved.rs`.
- `w.cols` / `w.det_cols`: `lib.rs` (keep_only effect), `settings.rs`
  (Source Column), `right_dock.rs` (Columns), `state.rs` (hide/show all,
  Undo::Cols, `view_cols`), `saved.rs`.
- `w.search.found/error/pending`: `grid.rs` (paint, ruler), `view_bar.rs`,
  `inspector.rs`, `focus_pane.rs`, `mcp/tools.rs`.
- `w.fh.passing`, `w.fh.paints`, `w.fh.columns`: written only by
  `FilterHl::start`; read by `focus_pane::list_lines` (passing),
  `grid.rs:611` (paints), `right_dock.rs`, `state.rs::column_gone` (columns).
- `w.fp.*`: `focus_pane.rs` (most), `grid.rs`, `history.rs`, `bottom/view.rs`.
- Installers: `search::install` (lib.rs `App`), `fh.start` (was called in
  `right_dock::right_dock`, i.e. in the UI tree: under the theme rebuild and
  only while no Device tab shows; nothing depended on that order: the
  effects only read signals), `focus_pane::install` (lib.rs `App`).
- `search::GENERATION` was one static for the window and MCP never used it
  (`search_rows` passes its own cancel).

## What 2.1–2.7 did (the API to build on)

- `state.rs`: `ViewId(u32)` (`ViewId::USER` = 0), `GroupId(u32)` (only the
  key; the group table is task 3.1), `TabView` (named so: nsh's prelude has
  an element `View`) with one signal per field: `file, query, regex, filter,
  time_from, time_to, filter_columns, cols, det_cols, selected, focus_tabs,
  focus_active, found, search_error, pending, passing, paints, columns,
  listed`, its `owner` and its `runs` (`ViewRuns`: one `Latest` each for
  Search, passing rows, paints; the last work of passing rows and lines).
  `TabView::capture()` gives a `ViewState`; `TabView::new(w, id, &ViewState)`.
- Installers, one per View, under its owner: `search::start(v, w)`,
  `filter_hl::start_view(v, w)`, `focus_pane::list_lines(v, w)`, and the
  View's `follow` (its `file` follows the tab's Log Space as read: a Live
  batch, a read again). Work numbers come from `filter_hl::next_work()`
  (one counter for all Views, so a mirrored result never equals another's).
  `fh.start` now runs once, in `App`.
- `Ws`: `shown: Signal<ViewId>`, `views: Signal<Vec<TabView>>`;
  `w.user_view()` is the window's signals as a View; `w.view(id)`,
  `w.tab_view(i)` (an Agent Tab's View, or the user's for the shown user
  tab), `w.agent_tab(group, space, part)`, `w.open_agent_tab(group, space,
  part) -> Option<ViewId>`, `w.show_view(id)`, `w.shown_tab_tracked()`,
  `w.user_key()`. `close_tab` drops an Agent Tab's View.
- **The user's tabs are as before**: they all show View 0 and still
  `capture`/`apply` on a switch (design, decision 1). An Agent Tab's View is
  shown by mirroring it into the window's signals, both ways
  (`start_mirror`); meanwhile the window's own effects wait
  (`TabView::mirrored`) and its results come from the View. So while an
  Agent Tab shows, `w.query` etc. are that tab's, and the user's view lives
  only in its `SpaceEntry` (kept by `show_view`). A Command acting on `user`
  then must write the kept `ViewState` (or the user's tabs move to Views of
  their own first).
- `TabRef { view, group }` (`serde(default)`, not written for the user's
  tabs, so `spaces.json` is unchanged); a tab is one of a kind by
  `(space, part, group)`. `SpacesFile::now` writes the user's tabs only;
  `from_json` drops a tab with a group. `let_go_unless_tabbed` counts every
  tab in `w.tabs`, Agent Tabs too. Close Other/All Tabs leave Agent Tabs.
  Remove Log Space closes its Agent Tabs first (Undo does not bring them).
- Not done here, known: `Undo::Cols`/`Undo::Filter` key by `(space, part)`
  only, so an Undo made on an Agent Tab could apply to the user's tab of the
  same Log Space; Settings' Source Column updates only the window's `cols`;
  Find's hits (`fp.hits`) are worked out for the shown View only; the
  Bottom View may show by itself when an agent sets a first Search on the
  Agent Tab the user is looking at (`bottom::auto_show`).

## What 3.1–3.6 did (Agent Groups: the API for the MCP tools)

- `agent_group.rs`: `Ws.groups` (`Groups { list: Signal<Vec<AgentGroup>> }`),
  `AgentGroup { id, code, name, color, follow, busy, open }`; session only.
  A group's Agent Tabs are the tabs of `w.tabs` with its key (`w.group_tabs(id)`).
  `GROUPS_MAX` = 4, `TABS_MAX` = 8, `DEFAULT_NAME` = "Agent".
- `open_group` → `w.open_group(name) -> Result<(GroupId, code), String>`
  (code: 32 hex digits from `getrandom`); every later call →
  `w.group_by_code(&code) -> Result<GroupId, String>` (Err says it is closed).
- `open_tab` → `w.open_group_tab(group, space, part) -> Result<ViewId, String>`
  (gives the existing tab; refuses the ninth); with `paths`, open the Log
  Space first (`left_dock::set_made_by` for the mark), then this.
- `list_tabs` → `w.group_tabs(group)` + `w.view(t.view)`; `close_tab` →
  `w.close_agent_tab(view)`. The user's Close group → `w.close_group(group)`.
- After a mutating call on an Agent Tab: `w.agent_touched(group, view)`
  (shows it only while the group follows). Around every call of a group:
  `w.group_busy(group, true)` … `w.group_busy(group, false)` (counted; 8.4).
- The user leaving for another tab (tab bar, sidebar) calls `w.follow_off()`.
- "Apply to my view": `w.apply_to_my_view(view)`, `Undo::Applied`; writes the
  user's view where it lives (the window's signals while its tab shows, else
  the `ViewState` its Log Space keeps). `ViewLooks` also carries the whole
  `SpaceHighlights` (Template followed or own list, rules off), written to
  `SpaceEntry::highlights` in the same Undo step.
- Highlight state (openspec `per-space-highlight-templates` §7): an Agent Tab
  has its own `SpaceHighlights` in `TabView::highlights` (None for the user's
  View, whose is `SpaceEntry::highlights`), copied from the user's Log Space
  by `agent_group::start_agent_highlights` when `open_agent_tab` makes the
  View. `w.highlights_of(view)` / `w.set_highlights_of(view, h)` read and
  write either; `agent_group::sync_window_rules(w)` makes `w.fh.rules` the
  list in force of the View shown (also called by `show_view`).
  `TabView::rules_in_force(w)` is what a View paints with (the user's: the
  window's `w.fh.rules`; an Agent Tab's: its state's effective list, tracking
  `w.groups.templates` and the Theme). A change to the Template library:
  call `w.agent_templates_changed(deleted)` so Agent Tabs follow it.
- Group colours: `agent_group::group_colors()` (see its comment).

## Commands on a `Ctx` (tasks 4.1, 4.3, 4.4, 4.6–4.8)

For the MCP tools wave (7.4, 7.5) and task 4.5.

- `cmd_ctx::Ctx { w, view: ViewId, args: Value, actor: Option<String> }`.
  `Ctx::shown(w)` (Shortcut, Command Palette: the View shown, no args),
  `Ctx::on(w, view, args, actor)` (MCP), `cx.with_args(json)` (a dialog
  confirmed). Helpers: `on_screen()`, `tab_view() -> Result<TabView>` (Err
  for the user's View while an Agent Tab shows, or a closed tab),
  `window() -> Result<Ws>` (Err `OFF_SCREEN` when not shown), `has_args`,
  `arg/text/flag(name)`, `show_line(n)` (on screen `w.show_line`, else
  only the View's `selected`), `note(text) -> {"message": text}` (says it
  on the status bar only on screen).
- `palette_ui::Command` gained `args: &'static [Arg]`, `asks`, `needs:
  mcp::Level` (default Control), `palette` (false: left out of the
  palette list), `device_arg` (see below), `scope: Scope { View, Window }`, and `run:
  Run = Rc<dyn Fn(&Ctx) -> Result<Value, String>>`; run it with
  `c.call(&cx)`. Constructors: `Command::view(id, group, title, fn(&Ctx))`,
  `Command::window(.., fn(Ws))` (only on the View shown),
  `Command::shared(.., fn(Ws))` (a setting, a dock: any View). The
  adapter `Command::new`/`from_ws` and `Scope::Unconverted` are gone (4.9).
- `palette_ui::available(w, view, c)` / `Here::of(w, view)`: a View not
  shown refuses Window Commands (`OFF_SCREEN`).
- `run_command` today: `Ctx::shown`, `gate(c.needs)`, `available`, then
  `cmd_args::check(None, c.args)` (so a Command with a required arg is
  refused instead of opening a dialog), then merges the object the Command
  returns into its answer. Wave 7 swaps in `target` -> `ViewId` and the
  sent `args` (`view_testing::run_command` shows the shape).
- A Command asks only without `args`: no args from a Shortcut opens the
  dialog/field; the dialog calls the same function with `args` (Go to
  Time's field, Color…'s menu, Export Lines' save dialog).
- Async work (Next/Previous Error, Go to Time) runs under the View's
  owner and returns `Null`/`{"time"}` at once: the row is known later
  (task 7.3's `on_ui_until` can wait on the View's `selected`).
- Scope of each converted group: View — Navigate, `search.find` (`text`,
  `regex`), `search.regex`, `bookmark.add_lines`/`add_to_last` (the View's
  selected line, `by` = actor), `focus_pane.find` (`text`, `regex`),
  `focus_pane.toggle_find_filter`, `live.pause`/`clear`/`load_more`;
  shared — `inspector.toggle_pretty`, `focus_pane.toggle_search_highlight`;
  Window — `panel.*`, `inspector.toggle`, the Bottom View's, `marker.add`,
  `highlight.add_everywhere`, `highlight.color` (`color`, `everywhere`),
  `focus_pane.save_lines` (`path`), the other `focus_pane.*`,
  `live.follow`; View since 4.5: `live.follow_other` (`paths`).
- `on: fn(Ws) -> bool` still reads the window (the View shown).

## View Commands with args (tasks 5.1–5.7)

In `view_cmds.rs`, registered in `palette_ui::builtin` in their groups'
places. All `Scope::View` (run on a hidden Agent Tab; on the View shown
they call the UI's own functions, so the status bar's note and Undo come
as from the UI). `palette: false` unless noted "(palette)". Rows are
0-based (as `read_rows`). Each returns JSON of what it did.

- Search: `search.clear` (palette) → `{query}`; `search.set_regex` `on`:Bool!
  → `{on, query}`. (`search.find` `text`, `regex` sets the expression.)
- Filter: `filter.set` `column`:Text!, `show`/`hide`/`off`:Texts, `only`:Bool
  → `{column, show, hide, conditions, paused}`; `filter.set_custom`
  `column`!, `text`!, `state`: show|hide|off; `filter.clear_column` `column`!;
  `filter.set_time_range` `from`, `to` (Text, "" empties; one needed)
  → `{from, to, conditions}`; `filter.clear_time_range` (palette);
  `filter.pause` `on`:Bool (palette, on/off) → `{on, conditions}`;
  `filter.clear_all` (palette). `column` is a key or panel name (LEVEL);
  checked against the View's Filter columns once worked out (a column with
  too many values refused; `time` → use the Time Range). Passing rows are
  worked out after: read them with `get_state`/`read_rows filtered`.
- Columns: `columns.hide` `column`!, `columns.show` `column`! → `{hidden|shown:
  NAME, columns:[keys drawn]}`; `columns.show_all` (palette) → `{showed: n}`.
  Pin: not done (the app has no pinned column to reuse).
- Navigate: `navigate.go_to_row` `row`:Int! → `{selected}`;
  `navigate.select_rows` `from`!, `to` → on screen the gutter's Line
  Selection (`{selected, lines}`); on a hidden tab only `from` is selected
  (`lines: 0` + `message`: the Line Selection is the window's).
  Level Markers: `navigate.next_warning` / `navigate.prev_warning` (palette;
  like the status bar's warning count; Null result, async as Next Error).
- Bookmark (shared by every View; `by` = actor): `bookmark.create` `rows`:Ints!,
  `note`, `list`:Int → `{bookmarks:[ids], list, rows}`; `bookmark.add_rows`
  `bookmark`:Int! (a `Bookmark::id`), `rows`! → `{bookmark, lines}`;
  `bookmark.rename_list` `list`!, `name`! → `{list, name}`;
  `bookmark.close_list` `list`! → `{closed, moved, to}`;
  `bookmark.switch_list` `list`! (hidden tab: only `w.bottom.list`).
- Marker (`by` = actor): `marker.paint` `row`!, `text`! (first place in the
  stored line, case as written), `color`: SWATCH_NAMES → `{row, from, to,
  color}` (bytes); `marker.remove` `row`!, `text` (none: the whole row) →
  `{row, removed}`.
- Highlight Rules (of the target tab, `log_only: false`: an Agent Tab's own list,
  or with `target` `user` the user's Log Space's; never a Highlight Template, no
  tool takes one as target; the user's tab says it on the status bar with one
  Undo, `Undo::ViewHighlights`; an Agent Tab says nothing; a rule edit of a tab
  that follows a Template makes its list its own, ●; the switch `on` never
  does; ids from `hl_template_store::next_rule_id`; logic in
  `agent_group::{add_rule, edit_rule, remove_rule}`): `highlight.add_rule`
  `rule`:Text! (as New rule: `LEVEL = ERROR` or an expression), `color`:
  Orange|Amber|Green|Blue|Purple|Pink (`filter_hl::RULE_COLOR_NAMES`) →
  `{id, rule, color, on}`; `highlight.edit_rule` `id`!, `rule`, `color`, `on`;
  `highlight.remove_rule` `id`! (Undo).
- Focus Tab (by number "Focus Tab N"): `focus_tab.open` `find`, `regex`,
  `find_filter` → `{tab, tabs, open}` (on screen the Bottom View shows it,
  as +); `focus_tab.close` `tab` (none: the open one; the last stays);
  `focus_tab.switch` `tab`!. `focus_pane.toggle_find_filter` now takes `on`.
- API added for the MCP side: `TabView::{on_screen, fmt_fields, merged,
  layout}`, `Ws::{shown_view, hide_column_in, show_column_in,
  show_all_columns_in, mark_range, remove_markers, add_rows_to_bookmark}`,
  `filter_hl::{clear_filter, clear_time_range}`, `FilterHl::{push_rule,
  edit_rule}`, `bookmarks::rename_list`, `focus_pane::{add_view_tab,
  close_view_tab, close_among}`. Tests: `tests/view_commands.rs` (not run).

## Workspace, Log Space, Settings and Devices Commands (4.5, 4.9, 5.8–5.10)

For the MCP tools wave (7.4, 7.5, 6.4). Every Command now runs on a `Ctx`;
`tests/agent_commands.rs` runs them as an agent on a hidden Agent Tab and on
`user`, and checks the registry (what asks or is `palette: false` takes
`args`; `device_arg` is a required arg and `needs` is devices).

- **`Command.device_arg: Option<&'static str>`**: the argument naming the
  Device a Command acts on. `run_command` must call
  `gate(w, c.needs, c.device_arg.and_then(|a| args[a].as_str()))` (today it
  passes `None`). Set on `devices.connect`, `devices.disconnect`,
  `devices.transfer` (all `device`, `needs: Level::Devices`). Run with
  `actor` Some, these also call `gate` themselves, as does
  `live.follow_other` for a Live Log Space on a Device (its Device is the
  Log Space's, not an argument; `needs` stays Control so a local one runs).
- **The box and the switches**: no Device Command has an `agents`
  argument (`cmd_args::check` refuses it), and every Device save goes
  through `devices::cmds::save_device(w, old, d, agent)`, which calls
  `gate::device_change_allowed` when `agent`. `settings.set` refuses the
  Agents page's keys when `cx.actor.is_some()` (`pref_change_allowed`), a
  reset too.
- **Only for agents (`palette: false`)**: `settings.set` (`key`, `value`
  scalar, `reset`), `settings.set_shortcut` (`command`: a palette id or a
  Keymap id, `shortcut`: `cmd-shift-f`), `log_space.remove_file` (`file`,
  `space`), `log_space.set_format` (`format`: name, id or "Auto-detect";
  `file`; `every`: also every file's Source File's Log Format, no card;
  `space`), `devices.edit` (`device`, `new_name`, fields),
  `devices.delete` (`device`), `devices.connect`, `devices.disconnect`
  (`device`), `devices.transfer` (`device`, `direction` download|upload,
  `files`, `to`).
- **Ask without args, take them** (one path: the dialog calls the same
  function): `workspace.open` (`paths`, `kind` static|live, `name`,
  `names`, `into`; ends in `picker_ui::open_local` / `live::follow_local`,
  as the picker's Open), `workspace.quick_connect` (`address`: saves the
  Device via `devices::quick_save`, never connects), `devices.add` (`name`,
  `kind`, `host`, `user`, `port`, `sign_in`, `key_path`, `asks`, `jump`,
  `tags`, `default_logs`, `adb_serial`, `serial_port`, `baud`,
  `log_command`, `variables`: the Device Variables as the Settings field
  holds them, all of them, read by `parse_vars`, a line it would not keep
  refused; Allow devices when an agent sets them, commands-review 16),
  `theme.select` (`name`), `diagnostics.save` (`path`; no
  Finder for an agent), `log_format.edit_this` (`format`, Window: opens the
  editor page), `commands.add_set` (`name`, `devices`), `commands.import`
  (`paths`), `live.follow_other` (`paths`, on the View's Live Log Space),
  `log_space.rename` (`name`, `file`, `space`), `log_space.add_files`
  (`paths`, `names`, `space`). `log_space.reload` (`space`) asks nothing.
  `devices.import_ssh` no longer `asks` (it never did: it imports every
  host at once) and gives `{"imported": [...]}`.
- **Scope**: the docks, Settings/Keymap pages, Theme, Performance Monitor,
  Diagnostics, Commands dock, Devices and Log Space Commands run whatever
  the View (`shared`/`view`): an agent's `target` may be a hidden Agent Tab
  and they still act (the spec: never refused for being the window's).
  `workspace.close_tab` closes the target's tab (an Agent Tab's, shown or
  not). Window only: `workspace.close_other_tabs`, `close_all_tabs`,
  `command_palette.toggle`, `*.show_history`, `log_format.edit_this`, and
  Terminal Commands (`terminal./…`, still `needs` Control: 6.4 sets
  Devices and runs them).
- **Results**: Device Commands give `{"device", "connected"/"connecting"}`,
  `{"downloading", "to"}`, `{"uploading", "to"}`; `workspace.open` gives
  `{"opening": [...], "kind", "into"}` before the read ends (7.3 waits on
  the new Log Space); `devices.connect` returns while connecting (7.3 can
  wait on `w.dev.rt_of(name).conn == Conn::On`).

## The MCP tools on Agent Groups (tasks 6.4, 7.1–7.8, 8.1, 8.4, 8.5)

Ten tools (`tools.rs`): `get_state` (`state.rs`), `list_tabs`,
`open_group`, `open_tab`, `close_tab` (`groups.rs`), `read_rows`,
`search_rows` (`rows.rs`), `list_commands`, `run_command` (`cmds.rs`),
`app_logs`. `tools::INSTRUCTIONS` is what every client is told first.

- **Target** (`target.rs`): `target` is an Agent Tab's id (its View's
  number, as a string; `tab-7` also reads) or `user` (= `w.shown`, the View
  the window shows: an Agent Tab while one shows). `resolve(w, target,
  group, changes)`: a change on an Agent Tab needs its group's code; reads
  do not; another group's tab is refused. `get_state`, `list_commands`
  default to `user`; `run_command`, `close_tab` require `target`.
- **Busy and the log** (8.4, 8.5): every tool of a group calls
  `target::enter` (busy +1 on the UI thread; the returned `Busy` posts -1
  when dropped, however the call ends, via `bridge::post`). `logged` gets
  the group's name through `Who` and writes `MCP <tool> [<name>]: N ms`.
- **Notes** (8.1): `cmd_ctx::acting(actor, f)` puts the agent's name before
  everything `w.say` says inside `f` (`state::toast_for` calls `by_agent`).
  `Ctx::note` says nothing for an Agent Tab (only `told`, for the waiting
  call: `Groups::said`); `Ctx::shared_note` (Live Pause, Clear, Load more:
  data every View shares) is always said, with the name.
- **Waiting** (7.3): `run_command` and `open_tab` use `on_ui_until`
  (`timeout_s`, default 120, at most 600; past it `target::still_running`).
  What `run_command` waits for (`cmds::wait_for`), by id:
  - `navigate.*`: the View's selected line moves, or the Command `note`s
    (found nothing), or 20 s (a jump onto the line already selected).
  - `live.load_more`: a file of the Live Log Space shows `Top::Loading`
    then not, or its held lines change (nothing when it cannot load more).
  - `devices.*`/`device.*` with `connect` (not `disconnect`) in the id:
    the Device named by `args.device` (else `args.name`) is `Conn::On`;
    `Off`/`Lost` after `Connecting` fails; a sign-in question fails with
    "the user must answer". With `transfer`/`upload`/`download`: every
    Transfer with an id from `dev.next_transfer` before the run has
    finished (an error fails the call). **These ids and arg names are a
    convention for the Device Commands of 5.x**; they also make the
    Command need Allow devices whatever it declares, gated on that Device.
  - `terminal./name`: its output and exit code (below). Else: at once.
- **Terminal Commands** (6.4, `term.rs`): run by name only, through
  `run_command` with `args: { device?, args?: [word…] }` (`term::TERM_ARGS`,
  shown by `list_commands` as their schema). Each word is letters, digits
  and `-_.:/=@,+`, not starting with `-` (`safe_word`): nothing an agent
  sends can reach a shell as syntax. `/bookmark`, `/clear`, `/help` steps
  are refused. The Device: `args.device`, else the one the target's Live
  Log Space follows; gated `Level::Devices` with it. Connected first
  (`devices::connect_quiet` + 60 ms poll, as the Commands tab), then
  `engine::run_steps` into a capturing `Sink`; the answer has `output`
  (stdout+stderr lines, colours stripped), `exit_code` (0 when all ended
  well, N from the failing step's `exit N`, null when there was none) and
  `ok`. `terminal.rs` is untouched.
  A run never outlives its call (commands-review 01): at `timeout_s`
  (`Outcome::over`, a `set_timeout` under the call's wait) the capturing
  `Sink` is no longer `live`, `engine::shell` ends the step on the Device
  (`Remote::exec`'s `stop`: SSH `ExecStream::terminate`, TERM then the
  channel closed) and the answer has what it printed so far plus
  `stopped`. The call waits `timeout_s` + 5 s for that answer; past it
  (still connecting) the wait's signals go, so the run runs nothing. The
  output kept is the last 256 KiB (a line at most 16 KiB), with how many
  lines were cut.
- **open_tab** (7.2): `space` (+`file`) opens the group's tab
  (`open_group_tab`); a Static Log Space no tab reads is read again with
  `Ws::read_quietly(Some(id))` (no tab shows, no note; the tab closes if
  the read fails); a Live one is followed again (`live::reopen`, gated on
  its Device) under `state::quietly` (`follow_open` then does not
  activate). `paths` (absolute or `~/`, checked first: nothing is made for
  a path that is not there) with `kind` static: the Static Log Space with
  the same files if there is one, else `read_quietly(None)` makes a new
  one; then `left_dock::set_made_by` and an "Opened …" note with the
  agent's name. `kind` live: `live::follow_local` quietly, `made_by` set.
  The call answers once the tab's View has its lines (`rows`).
- **list_commands / run_command** (7.4, 7.5): `needs` is
  `max(c.needs, Control)` (Devices for Terminal and Device work);
  `runnable` = gate, then `palette_ui::available` for the target's View;
  a Terminal Command that asks before running (or runs one that does) is
  never runnable, said first (`term::asks_user`, commands-review 15).
  `run_command`: gate Control → `user_only` (a `settings.*` Command's `key`
  on the Agents page, a `devices.*` one setting `agents`) → resolve →
  gate `needs` (with the Device) → available → `cmd_args::check` →
  `c.call(Ctx::on(w, view, args, Some(actor)))` under `w.root` and
  `acting`. The answer: what the Command returned (object keys merged),
  `on` (toggles, user View only), `message` (a new status-bar note or what
  the Command `note`d), `view { selected_row, rows, passing }`. A change
  of an Agent Tab calls `agent_touched` (Follow agent).
- **get_state** (7.6): `target` (default `user`), `group` (marks `mine`),
  `include` ⊂ {bookmarks, highlight_rules, settings, log_formats}. Each Log Space
  in `spaces` has `row_order` (`RowOrder::name()`: received / time / file /
  auto, openspec `row-order`). `highlight_rules`
  is one object for `target`: `{target, template: {id, name, gone}|null,
  following, edited (the ●), template_changed, rules: [{id, rule, kind, color,
  on}]}` (it was an array of the Project's rules). `log_formats`: each format
  and an Auto-detect entry (`auto_detect: true`) carry `highlight_templates:
  {default, templates: [{id, name, default (★), rev, rules}]}`, read only. `view`
  (also under the old key `space`): rows, `passing`, search, filter
  columns (show / show_containing / hide / hide_containing), time range,
  columns shown / hidden, selected row, Focus Tabs, follow/paused. Groups
  never carry their code; Devices never a key path, Server id, answer or
  password; settings carry `user_only` for the Agents page.
- **read_rows / search_rows** (7.7): `space` or `target` (+`group`);
  `filtered` needs `target` and reads the View's `passing` (refused while
  it is being worked out for the rows shown); search intersects with it.

Hooks outside `mcp/`: `cmd_ctx.rs` (`acting`, `by_agent`, `shared_note`,
`told`), `agent_group.rs` (`Groups::said`), `state.rs` (`toast_for` →
`by_agent`; `quietly`/`is_quiet`; `read_quietly` and `read`'s `quiet`),
`live/mod.rs` (`follow_open` skips activate when quiet; Pause/Clear/Load
more `shared_note`), `left_dock.rs` (`set_made_by` used). No edit to
`palette_ui.rs` or `terminal.rs`.
