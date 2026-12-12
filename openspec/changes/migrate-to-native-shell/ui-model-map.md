# UI model map (task 3.1)

Analysis only. Source: `claude/migrate-to-native-shell` @ `4c4cbcb`, `crates/log_gpui/{src,tests,examples}`. No code was changed.
Read with `design.md` (D2 view/view-model boundary, D4 plain-Rust view-models, D7 tests), `tasks.md` 3.2-3.9 and ADR 0018.

## 0. What the code actually looks like (findings that shape the plan)

1. **There is one GPUI `Entity` that matters: `AppView`** (`crates/log_gpui/src/app/mod.rs:108`, about 130 fields, 708 lines in `mod.rs`). Every `src/app/*.rs` file is an `impl AppView { .. }` block over those same fields (`tabs.rs`, `spaces.rs`, `filter.rs`, ... files; `src/app/` + `src/app/view/` + `src/ui/` total about 33.6k lines). `src/app/view/*.rs` (18 files) are `impl AppView { fn render_*() }` too. The only other `Entity`/`Render` types are `FocusWindowView` (`app/focus_window.rs:18`, the Focus Window, a second OS window that reads `AppView`) and small drag ghosts (`ResizeDrawer`, `ResizeColumn`, `ResizeInspector`, `ResizeContextSidebar`, `ResizeFocusPane`, `DragRule`, `PanelDrag`, `PanelResizeDrag`), which are presentation only. `src/ui/*.rs` (21 files) are stateless `render(..)` helpers that take `Entity<AppView>`.
   Consequence: "one view-model per Entity" does not exist. The view-models must be **carved out of `AppView`'s fields**, by feature. Tasks 3.2-3.8 are therefore slices of one struct, which is why the prelude (section 1) is needed.
2. **GPUI types that leak into state** (these need a replacement in `log_core::ui_model`, none exist today):
   | GPUI thing | Where | Replacement (section 1) |
   |---|---|---|
   | `Context<Self>` (`cx.notify`, `cx.spawn`, `background_executor().timer`, `cx.defer`) | every `app/*.rs` (204 `cx.notify`/`cx.emit` uses) | `Cx` |
   | `Entity<InputState>` / `EditorState` + `cx.subscribe(InputEvent::{Change,PressEnter{shift},Blur})` | 72 `Entity<InputState>`/`EditorState` mentions, in `mod.rs`, `filter.rs`, `spaces.rs`, `server_dialog.rs`, `remote_picker.rs`, `remote_command.rs`, `quick_connect.rs`, `ssh_import.rs`, `open_in_full.rs`, `format_editor.rs`, `rename.rs`, `go_to.rs`, `raw.rs` | `TextField` |
   | `FocusHandle`, `.focus(window, cx)` (35 uses in 16 files) | `mod.rs`, `focus.rs`, `search.rs`, dialogs | `Effect::Focus(FieldId)` |
   | `Bounds<Pixels>` cells written while painting (`canvas_bounds`, `pane_bounds`, `context_body_bounds`), `autoscroll_pointer: Point<Pixels>` | `mod.rs`, `text_select.rs`, `focus.rs`, `context_layout.rs` | `Viewport` (f32) |
   | `UniformListScrollHandle`, `ScrollHandle` (52 uses in 13 files) | `mod.rs`, `raw.rs`, `focus.rs`, `search.rs`, `tabs.rs`, `live.rs` | `ScrollModel` |
   | `cx.write_to_clipboard` (8), `rfd`/`prompt_for_paths` (6), `open_window`/`remove_window` (3), `window.refresh()` (26), `on_window_should_close` (2) | `selection*.rs`, `spaces.rs`, `focus_window.rs`, `mod.rs` | `Effect` enum |
   | `ColorPickerState` + `ColorPickerEvent` | `mod.rs:216`, `color.rs` | `ColorPicker` plain struct (3.4) |
   | `Instant::now()` (8) + gpui executor timers (debounce 500 ms session save, search/Find debounce, time-range debounce) | `persist.rs`, `search.rs`, `focus.rs`, `filter.rs`, `time_histogram.rs`, `row_flash` | `Clock` |
3. **Cross-group call volume** (distinct `self.method()` calls into methods that live in another group's files; computed over the file ownership of section 2.8): 3.7 -> 3.2: 117, 3.7 -> 3.3: 152, 3.8 -> 3.2: 71, 3.4 -> 3.3: 70, 3.2 -> 3.3: 68, 3.3 -> 3.2: 48, 3.6 -> 3.3: 38, 3.4 -> 3.2: 37, 3.6 -> 3.2: 30, 3.4 -> 3.6: 20, ... 3.2 (tabs/Project/open view) and 3.3 (raw rows) are **hubs**: nearly every other group reads `rows()`, `active_project()`, `schedule_session_save()` and `raw_sections()`. Seven agents cannot each move their `impl AppView` blocks into core without first freezing those entry points (section 1.3).
4. **Files that hold more than one group's code** and would collide if two groups edited them: `app/mod.rs` (struct + `with_services`), `app/view/mod.rs` (`Render for AppView`), `app/view_settings.rs` (sidebar toggles + zoom/density/theme + phrase colors + column resize + drawer resize), `app/view/status_bar.rs` (status labels + live buttons/progress), `app/view/raw_view.rs` (Raw View + live rows/break strips/reading tail), `app/view/toolbar.rs` (search + view-mode + histogram + fold-all), `app/view/dialogs.rs`, `ui/canvas.rs` (1796 lines; Parsed View grid but paints Highlight/Search/selection), `ui/settings.rs` (every settings page). Section 1.2 (P0.3) splits or assigns them.
5. **Tests**: 74 test files (372 `#[gpui::test]` fns) + 2 shared harness files (`tests/common/mod.rs`, `tests/common/fake_live.rs`) = **76 files** using `VisualTestContext`/`TestAppContext`; 3 probes in `examples/` also use it (`perf_probe.rs`, `memory_budget_probe.rs`, `view_memory_probe.rs`, task 4.13). Only 25 `simulate_keystrokes` calls and 114 `debug_bounds`/`simulate_*` lines exist in all of `tests/`, 40 of them in `new_space_dialog_test.rs`. Almost every test is model logic reached through a window only because `AppView` needs one. Section 3 maps each.

## 1. Prelude (P0): must land before any of 3.2-3.8 starts

The prelude is one worktree, one merge, **serial**. It adds no behaviour. Its aim: after it merges, each group edits a disjoint set of files (section 2) and compiles against frozen cross-group signatures.

### 1.1 Minimal common interface (`crates/log_core/src/ui_model/`)

New files, all owned by the prelude, empty of logic:

```
ui_model/mod.rs        pub mod cx, text_field, viewport, scroll, clock, ports, testing;
                       pub mod workspace, view, query, histogram, focus, sources, settings;   // one dir per group
ui_model/cx.rs         Cx, Effect, Apply, Inbox
ui_model/text_field.rs TextField, FieldId, FieldEvent
ui_model/viewport.rs   Viewport, Point, Rect (f32)
ui_model/scroll.rs     ScrollModel
ui_model/clock.rs      Clock (+ FakeClock)
ui_model/ports.rs      the six port traits (1.3), each with a stub impl for AppModel
ui_model/testing.rs    TestApp (replaces tests/common/mod.rs), FakeLive (replaces tests/common/fake_live.rs)
ui_model/<group>/mod.rs  empty; the group owns the whole directory
```

Core pieces (sketch, names final enough to code against):

```rust
/// Replaces `Context<Self>`. Passed to every command: `fn toggle_follow(&mut self, cx: &mut Cx)`.
pub struct Cx { /* dirty flag, effects, spawner, clock */ }
impl Cx {
    pub fn notify(&mut self);                         // = cx.notify(); also window.refresh()
    pub fn emit(&mut self, e: Effect);                // events out (below)
    pub fn now(&self) -> Instant;                     // Clock
    /// Background work, then apply the result on the model thread. = cx.spawn + background_executor().
    pub fn spawn_bg<T: Send + 'static>(&mut self, work: impl FnOnce(&Cancel) -> T + Send + 'static,
                                       then: impl FnOnce(&mut AppModel, &mut Cx, T) + Send + 'static) -> TaskHandle;
    /// Debounce / timers. = background_executor().timer(d).await; this.update(..)
    pub fn after(&mut self, d: Duration, then: impl FnOnce(&mut AppModel, &mut Cx) + Send + 'static) -> TaskHandle;
}
/// Closures come back through an `Inbox` the shell drains: GPUI glue = a `cx.spawn` loop; nsh glue = the
/// channel + signal-writer task of design D4 / task 4.2; tests = `TestApp::settle()`.
pub type Apply = Box<dyn FnOnce(&mut AppModel, &mut Cx) + Send>;

/// "Events out". A closed set of things a shell must do; every group adds variants in ITS enum, not here.
pub enum Effect {
    Focus(FieldId), SetText { field: FieldId, text: Text },      // sync_*_input, set_value
    ScrollRows { list: ListId, row: usize, align: Align },      // scroll_to_item
    Clipboard(String), PickPaths(PickRequest), Reveal(PathBuf),
    OpenFocusWindow, CloseFocusWindow, Notice(Text),
    Group(GroupEffect),                                          // GroupEffect = enum of 7 per-group enums, defined per dir
}

/// Replaces `Entity<InputState>`/`EditorState`: value, selection, placeholder; the shell mirrors it to the native control.
pub struct TextField { pub value: Text, pub selection: Range<usize>, pub placeholder: Text, /* .. */ }
pub enum FieldEvent { Change, PressEnter { shift: bool }, Blur }   // = InputEvent
// Commands are `field_changed(id, text)`, `field_enter(id, shift)`, `field_blur(id)`; `FieldId` is an enum/ID owned by the prelude.

pub struct Viewport { pub bounds: Rect, pub rows_in_view: usize, pub first_row: usize }   // written by the view, read by the model
pub struct ScrollModel { pub offset: f32, pub request: Option<RevealRequest> }
```

`AppModel` (core) is the plain struct that **owns the state moved out of `AppView`**, partitioned per group:

```rust
pub struct AppModel {
    pub workspace: workspace::State,   // 3.2   (WorkspaceState, tabs, sidebar, loads, warm, confirm, notice, persistence)
    pub view:      view::State,        // 3.3   (view_mode, raw, selection, text selection, markers)
    pub query:     query::State,       // 3.4   (filter_*, search_*, highlight_*, color_bar, rule_form, go_to, paint scans)
    pub histogram: histogram::State,   // 3.5
    pub focus:     focus::State,       // 3.6   (FocusTabs, focus_rows, find, pane_*, floating_panels, context sidebar, inspector)
    pub sources:   sources::State,     // 3.7   (live, remote, server_dialog, picker, quick connect, import, full read, globs)
    pub settings:  settings::State,    // 3.8   (settings_section, keymap, formats, format_editor, column_layout, line_cache, palette, density, zoom)
}
```

In the GPUI app (kept to phase 4) `AppView` becomes `{ model: AppModel, /* gpui-only: InputState entities, FocusHandle, bounds cells, drag ghosts, focus_window handle */ }`, and a thin `GpuiShell` drains `Cx` after each call (`dirty -> cx.notify()`, `Effect -> window op`) and pumps the `Inbox`.

### 1.2 Prelude steps (serial, in this order; each its own commit)

| Step | What | Files touched (prelude only) |
|---|---|---|
| P0.1 | Add `ui_model/*` skeleton above, `pub mod ui_model;` in `log_core/src/lib.rs`, `TestApp`/`FakeLive`/`FakeClock`. Keep `cargo tree -p log_core` free of `gpui`/`nsh` (task 2.6 check). | `crates/log_core/src/lib.rs`, `crates/log_core/src/ui_model/**` (new) |
| P0.2 | Partition `AppView` fields into the seven `*::State` structs by the table in section 2 (pure field move: `self.filter_state` -> `self.model.query.filter_state`, mechanical rename in every `impl AppView`). Keep every method where it is. `with_services` builds each `State::new(..)`; the GPUI-only fields (inputs, handles, `Rc<Cell<Bounds>>`) stay on `AppView`. Types that live in `ui/` and sit in fields (`FloatingPanelState`/`PanelKind`/`PanelGesture`, `SettingsSection`, `PaneSource`/`PaneMode`/`PaneTab`, `ListLayout`, `StripProps`) are moved to the owning group's dir and re-exported at the old path (the owner may later delete the re-export). | `app/mod.rs`, all `app/*.rs` and `app/view/*.rs`, `ui/*.rs` that read a field (mechanical), `ui/floating_panel.rs`, `ui/settings.rs`, `ui/focus_pane.rs` (type moves only) |
| P0.3 | Split mixed files so each has one owner: `view_settings.rs` -> `view_settings.rs` (3.8: zoom, density, theme, minimap, histogram/value-color/syntax/search-highlight toggles, column pin/resize, `text_scale`), `sidebar_settings.rs` (3.2: `toggle_sidebar`, `toggle_context_sidebar`, project expand/collapse, drawer resize) and `phrase_settings.rs` (3.4: `phrase_colors`, `set_phrase_hue/rgb`, `preview_phrase`, `close_phrase_menu`). `view/status_bar.rs` -> keep status labels (3.2), move `live_status_label`, `copy_read_progress`, `read_progress_text`, `single_file_live_buttons`, `live_control_labels` to new `view/live_status.rs` (3.7). `view/raw_view.rs` -> move `live_actions_row`, `live_row_with_waiting`, `break_strip`, `render_reading_tail` to new `view/live_rows.rs` (3.7). Move `sync_log_name_column`/`log_name_column_visible`/`stream_column_visible`/`sync_stream_column` from `spaces.rs` to `columns.rs` (3.8). | the files named |
| P0.4 | Freeze the cross-group ports (1.3) as traits in `ui_model/ports.rs`, implemented on **`AppView`** by delegation to today's methods (so nothing moves yet) and on `AppModel` as `unimplemented!("owned by 3.x")` stubs, one `impl` per trait in the owning group's dir. | `ui_model/ports.rs`, `ui_model/<group>/port.rs` (new, owned by that group afterwards) |
| P0.5 | Port the test harness once: `tests/common/mod.rs` -> `TestApp::open(dir)`, `open_with_lines`, `open_with_session`, `settle()` (= `run_until_parked` + fake clock + inbox drain), `FakeLive`. Keep the GPUI harness in `crates/log_gpui/tests/common/` until 3.9 so un-migrated tests still run. | `crates/log_core/src/ui_model/testing.rs`, `crates/log_core/Cargo.toml` (`testing` feature, `tempfile` dev-dep) |
| P0.6 | Freeze the `UiEvent`/`GroupEffect` and `FieldId`/`ListId`/`DialogKind` enums with every variant the current code needs. Variants are listed by grep of `cx.emit`, `window.*`, `focus(window`, `scroll_to_item` call sites (about 130 sites) so groups rarely add one. | `ui_model/cx.rs`, `ui_model/text_field.rs` |

P0.2 is the large mechanical step (touches nearly all of `app/` and `ui/` but only renames field paths); it must be a single reviewed merge because every later change depends on it. Nothing in P0 changes a test: the existing 76-file suite is the safety net (`cargo test -p log_gpui` stays green after each step).

### 1.3 Frozen cross-group ports

Defined in `ui_model/ports.rs`; each trait is implemented in its owner's directory. Names are the existing method names (so call sites do not change), signatures take `&mut Cx` instead of `&mut Context<Self>`. These are the calls found in the call matrix (section 0, item 3); consumers may call only these.

| Port (owner) | Methods (current names) |
|---|---|
| `OpenViewPort` (3.2) | `rows()`, `rows_snapshot()`, `active_project()`, `active_project_mut()`, `active_space()`, `active_target()`, `active_tab_is_log_file()`, `empty_canvas()`, `schedule_session_save(cx)`, `persist_active_session()`, `refresh_after_space_change(cx)`, `rebuild_open_view_keeping_position(cx)`, `read_rows_soon(cx)`, `read_indexed_again_if_stale(cx)`, `active_file_ids()`, `file_id_of_entry(e)` |
| `RawPort` (3.3) | `raw_sections()`, `forget_file(id)`, `forget_raw_state(id)`, `flush_scratch_saves(cx)`, `reparse_edited_scratch_files(cx)`, `reapply_markers()`, `run_raw_search(cx)`, `raw_jump_next/prev(cx)`, `update_raw_highlights(cx)`, `note_recent_color(c)`, `toggle_view_mode(cx)` |
| `QueryPort` (3.4) | `apply_filters_and_refresh(cx)`, `apply_filter_change(cx)`, `apply_rows_appended(cx)`, `sync_view_index(cx)`, `rebuild_space_index(cx)`, `jump_to_row(r, cx)`, `jump_next_match/jump_prev_match(cx)`, `search_text_changed(cx)`, `find_matches(jump, cx)`, `supersede_search_scan()`, `record_search_history(cx)`, `activate_search(cx)`, `text_highlights()`, `highlight_rules()`, `add_text_highlight(..)`, `apply_bar_color(..)`, `drop_go_to_notice()`, `open_go_to_line(cx)`, `rule_form_add_custom(t, cx)` |
| `HistogramPort` (3.5) | `refresh_histogram(cx)` |
| `FocusPort` (3.6) | `refresh_focus()`, `extend_focus(..)`, `goto_entry(e, origin, cx)`, `current_line()`, `set_current_line(..)`, `line_ref_of_entry(e)`, `entry_of_line_ref(r)`, `active_search_mut()`, `on_focus_find_changed(t, cx)`, `flush_focus_find(cx)`, `focus_find_next/prev(cx)`, `toggle_find_filter(cx)`, `toggle_focus_pane(cx)`, `toggle_filter_builder(cx)`, `adopt_view_selection(cx)`, `apply_current_line(cx)`, `copy_focus_pane_lines(cx)`, `save_focus_pane_lines(cx)`, `move_focus_to_window(cx)`, `sync_search_input()` |
| `SourcesPort` (3.7) | `active_space_is_live()`, `is_dormant_tab(..)`, `drop_unused_remote_caches(cx)`, `delete_copy_of(..)`, `release_servers_without_open_tabs(cx)`, `top_row_anchor()`, `restore_top_anchor(..)`, `hold_info(id)`, `toggle_follow(cx)`, `toggle_pause(cx)`, `request_clear_current_file(cx)`, `open_servers_dialog(cx)`, `copies_root()`, `archive_cache_root()`, `copy_dirs_in_use()`, `archive_dirs_in_use()` |
| `SettingsPort` (3.8) | `text_scale()`, `sync_view_columns(cx)`, `sync_pane_columns(cx)`, `column_shown(..)`, `read_detected_fields(cx)`, `apply_log_formats(cx)`, `wanted_formats()`, `line_config()`, `unread_filter_notice(..)`, `execute_command(cmd, cx)`, `close_top_dialog(cx)` |

Rule for the parallel phase: group code calls other groups **only through a port**. While a port's owner has not merged, the `AppModel` impl is `unimplemented!`, so a group's own unit tests must not cross into a stubbed port; tests that do are the "join tests" listed in section 3 (marked `after:`) and run once both merged (section 4, step J).

## 2. Mapping: GPUI screen / Entity / state -> view-model, per group

Conventions. `State` = the `AppModel` sub-struct above. "Commands" are the plain methods (`&mut self, cx: &mut Cx`) the GPUI/nsh view calls; "Events out" are `Effect`s or fields the view polls (dirty-flag). "Stays in view" is everything that needs a window, pixels, or a native control. Every file path is under `crates/log_gpui/src/` unless stated; the view-model module is `crates/log_core/src/ui_model/<dir>/<file>.rs`.

### 2.1 Task 3.2: window, sidebar, Project, tabs (dir `workspace/`)

| GPUI source | Target module | State owned (moved out of `AppView`) | Commands | Events out | Stays in the view layer |
|---|---|---|---|---|---|
| `app/mod.rs` (window root: `workspace_state`, `confirm`, `notice`, `session_save_gen`, `persistence`, `file_name`, `file_format`, `refreshes`, `rows_epoch`); `app/view/chrome.rs`; `app/view/mod.rs` `render` | `workspace/window.rs` (`WindowModel`) | `WorkspaceState`, `ConfirmAction`, `notice`, `RefreshCounts`, `rows_epoch`, `applied_rows` | `show_notice`, `dismiss_notice`, `accept_confirm`, `cancel_confirm`, `request_delete_*` | `Effect::Notice`, `dirty` | title bar, window chrome, backdrop, `Render for AppView` composition (`view/mod.rs`, owned by P0/3.9) |
| `app/tabs.rs` (`OpenView`, tab switching, scratch/live/remote loaders), `app/view/tab_bar.rs`, `app/workspace_items.rs` | `workspace/tabs.rs` (`TabsModel`) | active tab/target, `view: ViewData`, `parsed_files`, `no_timestamp_files`, `tab_scrolled_to`, `longest_row` | `switch_to_tab`, `next_tab/prev_tab`, `select_tab_number`, `close_tab_at`, `close_active_tab`, `close_scope_at`, `set_tab_pinned`, `open_log_space_tab`, `open_file_view_tab`, `open_space_in_project`, `open_file_in_project`, `copy_tab_path`, `reveal_tab_file`, `restore_active_session`, `rows()` | `Effect::Clipboard`, `Effect::Reveal`, `Effect::ScrollRows(tab strip)` | tab strip drawing, `tab_scroll: ScrollHandle`, drag-reorder pointer handling, tab context menu items |
| `app/projects.rs`, `ui/project_node.rs`, `ui/project_switcher.rs` | `workspace/projects.rs` (`ProjectsModel`) | `project_switcher_open/index`, `project_renaming`, `project_rename_buffer`, `expanded_projects` | `toggle_project_switcher`, `switch_project_to`, `create_new_project`, `request_remove_project`, `remove_project_at`, `begin/commit_project_rename`, `project_rename_push_char` | dirty | switcher modal layout, project tree row (`SidebarItem`) |
| `app/spaces.rs` (`NewSpaceDialog`, `StartEdit`, Log Space/file CRUD, scratch files), `app/view/dialogs.rs` (`render_new_space_dialog`, `render_start_edit`, `render_confirm`, `render_notice`), `ui/space_menu.rs`, `ui/sidebar.rs`, `ui/sidebar_group.rs`, `ui/menu_list.rs` | `workspace/spaces.rs` (`SpacesModel`, `NewSpaceModel`) and `workspace/sidebar.rs` (`SidebarModel`) | `new_space`, `dropped_archives_reading`, `expanded_spaces`, `sidebar_state`, drawer width, `rename: RenameState` (see `rename.rs`), `LogSpaceKind` choice, starting time, staged files | `open_new_space_dialog`, `new_space_set_kind/step_kind`, `new_space_add_paths`, `drop_paths_on_window`, `new_space_create`, `create_log_space/live/remote`, `add_files_to_space`, `remove_file_from_space`, `rename_log_space`, `set_file_order`, `new_scratch_file_in`, `toggle_space_expand`, `load_demo` | `Effect::PickPaths`, `Effect::Reveal` | dialog layout, drop-zone highlight, sidebar rows, popup menus (`PopupMenu` items call commands) |
| `app/rename.rs` (`RenameState`, `RenameTarget`) | `workspace/rename.rs` | `renaming` + a `TextField` | `begin_rename`, `commit_rename`, `cancel_rename` | `Effect::Focus` | the inline `Input` |
| `app/persist.rs` | `workspace/session.rs` (`SessionSaver`) | `session_save_gen`, `persistence` | `schedule_session_save`, `save_session_now` (uses `Cx::after(SAVE_DEBOUNCE)`) | none | none |
| `app/loading.rs` (`FileLoad`, `QueuedLoad`, progress), `app/view/status_bar.rs` (status labels only after P0.3) | `workspace/loading.rs` (`LoadModel`), `workspace/status_bar.rs` (`StatusBarModel`) | `loads`, `load_queue`, `archive_queue`, `warm: WarmFiles`, `read_progress_shown`, `rows_reading`, `blocks_read_soon` | `queue_file_load`, `start_queued_loads`, `queue_read_again`, `drop_dormant_loads`, `reading_tail`, `status_bar_labels()` | progress as dirty + counters | status bar layout |
| `app/view_settings.rs` -> new `sidebar_settings.rs` (P0.3) | `workspace/sidebar.rs` | sidebar open/width, context sidebar open | `toggle_sidebar`, `toggle_context_sidebar`, `toggle_project_expand`, `toggle_all_projects`, `start/update/finish_resizing_drawer`, `reset_drawer_width` | dirty | drag ghost `ResizeDrawer` |
| `ui/platform.rs`, `ui/main_view.rs`, `ui/mono.rs`, `ui/mod.rs` | none | none | none | none | all of it (platform idiom, root view, monospace metrics helper) |

### 2.2 Task 3.3: Parsed View and Raw View (dir `view/`)

| GPUI source | Target module | State owned | Commands | Events out | Stays in the view layer |
|---|---|---|---|---|---|
| `app/raw.rs` (`RawViewState`, `RawSection`, `ScratchEditor`), `app/view/raw_view.rs` (Raw part), `app/raw_list.rs` (`RawRows`, `RawPos`, `RawSelection`) | `view/raw_view.rs` (`RawViewModel`), `view/raw_list.rs` (`RawListModel`) | `view_mode`, `raw`, `raw.soft_wrap`, collapsed sections, scratch editors (as `TextField`), `rows_epoch`-keyed `RawRows`, raw selection | `set_view_mode`, `toggle_view_mode`, `toggle_section`, `set_all_sections_collapsed`, `edit_scratch_file`, `set_raw_soft_wrap`, `flush_scratch_saves`, `run_raw_search(_keep_position)`, `raw_jump_next/prev`, `reveal_raw_line`, `select_raw_line`, `start/drag/finish_raw_selection`, `raw_list_mark_target`, `scroll_by`, `set_viewport` | `Effect::ScrollRows`, `Effect::Clipboard`, `row_flash` | the `Rope`/`EditorState` editor widget for a single Scratch file, section headers, break strip, hit-test pixel -> `RawPos` |
| `app/selection.rs`, `app/text_select.rs`, `app/marking.rs` | `view/selection.rs` (`SelectionModel`), `view/marking.rs` (`MarkerModel`) | `selected_row_pos`, `row_flash`, `text_selection`, `selecting`, `autoscroll_dir`, `autoscroll_running` | `selected_entry`, `move_by`, `jump_to_next/prev_marker`, `jump_to_next/prev_error`, `text_pos_at`, `start/drag/finish_text_selection`, `copy_text_selection`, `mark_selection`, `remove_marker_under`, `recolor_marker_under`, `reapply_markers` | `Effect::Clipboard`, `Effect::ScrollRows` | pointer -> (row, char) hit test (`canvas_bounds`), autoscroll timer tick (the nsh shell drives `tick(dt)`) |
| `app/selection_menu.rs`, `ui/selection_menu.rs` | `view/selection_menu.rs` (`SelectionMenuModel`) | `selection_menu: Option<SelectionTarget>`, `CellValue`, `MenuSource` | `on_parsed_right_click`, `on_raw_list_right_click`, `on_editor_right_click`, `menu_copy`, `menu_mark_here`, `menu_filter`, `menu_highlight_everywhere`, `menu_open_color_bar` (3.4 ports) | `Effect::Clipboard` | `PopupMenu` composition, labels from the model |
| `ui/canvas.rs` (`LogCanvas`, `RowEnv`, `BreakActions`, `CanvasColors`, `SyntaxPalette`), `ui/cells.rs` (`TextCell`, `Layer`, `Hit`) | `view/parsed_view.rs` (`ParsedViewModel`: `longest_row`, column layout state, visible row window API `rows_in(range)` returning cells' data) | the row window (`first_row`, `rows_in_view`), pinned/sticky columns via `ColumnLayoutState` (core) | `set_viewport`, `scroll_by`, `scroll_to_row`, `resize_column`, `auto_fit_column` (calls 3.8 column state) | `Effect::ScrollRows` | **all painting** (4.5 rebuilds it on `virtual_list`): text shaping, per-segment color, hit-testing, `CanvasColors`/`SyntaxPalette` (theme, 4.3), `TextCell` layer cells |

### 2.3 Task 3.4: Filter, Search, Highlight, Go To (dir `query/`)

| GPUI source | Target module | State owned | Commands | Events out | Stays in the view layer |
|---|---|---|---|---|---|
| `app/filter.rs` (`FilterUi`, `FilterScan`), `app/view/filter_panel.rs` (`ValueRow`, cards, time range) | `query/filter.rs` (`FilterModel`) | `filter_state`, `filter_index`, `filter_pass`, `filter_scan`, `filter_scanning`, `time_range_generation`, value search + `from/to` `TextField`s | `apply_filters_and_refresh`, `apply_filter_change`, `apply_rows_appended`, `toggle_filter_picker/column`, `pick_filter_column`, `filter_toggle_value`, `filter_add_expanded_custom`, `filter_remove_custom`, `filter_set_hide`, `filter_clear_column/all`, `toggle_filter_paused`, `on_time_inputs_changed/typed`, `find_longest_row` | dirty, `Effect::SetText` (time inputs) | chip/card rendering, `virtual_list` of values (`ValueRow`), popovers |
| `app/search.rs` (`SearchScan`), `ui/phrase_chips.rs` (`PhraseChip`), `app/view/toolbar.rs` (search part) | `query/search.rs` (`SearchModel`) | `search_generation`, `search_scan`, `search_history_at/streak`, `search_input_dirty`, the active tab's `SearchState` (core) | `run_search`, `search_text_changed`, `find_matches(_now)`, `jump_next/prev_match`, `jump_to_match_by_entry`, `jump_to_row`, `activate_search`, `type_search_query`, `record/step/pick/remove_search_history`, `search_history()` | `Effect::SetText(search_field)`, `Effect::Focus`, `ScrollRows` | phrase chip drawing + popover (the phrase *hue* state is `phrase_settings.rs`, 3.4 too), toolbar layout |
| `app/highlights.rs` (`PaintScan`, `RuleForm`), `app/view/highlights_panel.rs` | `query/highlight.rs` (`HighlightModel`) | `highlight_paints`, `rule_counts`, `paint_scan(_wanted)`, `rule_form`, `rule_search(_scope)` | `add/remove/toggle/move_highlight_rule`, `set_highlight_rule_color`, `recompute_highlight_paints`, `open/cancel_rule_form`, `rule_form_pick_column/toggle_value/add_custom/set_color/submit` | dirty | rule rows, drag handle (`DragRule`), `rule_menu` popup |
| `app/color.rs` (`ColorBar`, `ColorTarget`, `MarkScope`), `app/text_paint.rs`, `app/view/color_bar.rs` | `query/color_bar.rs` (`ColorBarModel`), `query/text_paint.rs` | `color_bar`, `bar_count`, `th_matcher`, `value_colors`, `value_sample`, `phrase_menu`, `color_picker` as `ColorPicker` | `open_mark_bar`, `open_bar_for_selection`, `open_recolor_bar`, `open_text_highlight_bar`, `open_rule_palette`, `set_bar_scope`, `apply_bar_color`, `preview_bar_color`, `close_color_bar`, `add/recolor/remove_text_highlight` | dirty | swatch grid, the custom picker widget |
| `app/go_to.rs`, `GoToState` | `query/go_to.rs` (`GoToModel`) | `go_to` + `TextField`, `go_to_notice` | `open_go_to_line`, `close_go_to`, `commit_go_to`, `go_to_hint` | `Effect::Focus`, `ScrollRows` | the bar |
| `app/view_settings.rs` -> new `phrase_settings.rs` (P0.3) | `query/phrase.rs` | `phrase_hues/rgbs` overrides | `phrase_colors`, `set_phrase_hue/rgb`, `preview_phrase`, `close_phrase_menu` | dirty | |

### 2.4 Task 3.5: Time Histogram (dir `histogram/`)

| GPUI source | Target module | State owned | Commands | Events out | Stays in the view layer |
|---|---|---|---|---|---|
| `app/time_histogram.rs` (`HistogramState`, `HistogramDrag`, `CountKey`), `ui/time_histogram.rs` (`StripProps`, `HistogramProps`), `time_histogram.rs` core (bins already in `log_core::time_histogram`) | `histogram/mod.rs` (`HistogramModel`) | `histogram`, count generation, zoom, axis, drag, collapsed | `refresh_histogram`, `histogram_set_visible`, `histogram_zoom`, `histogram_show_all`, `toggle_histogram_collapsed`, `histogram_mouse_down/drag/up(x)`, `histogram_set_time_range`, `histogram_clear_time_range`, `histogram_jump_to(_untimed)` | dirty; drives 3.4 filter via `QueryPort` | column drawing (4.6 custom draw), hover tooltip, pixel -> x fraction |

### 2.5 Task 3.6: Bottom View, Floating Panel, context sidebar (dir `focus/`)

| GPUI source | Target module | State owned | Commands | Events out | Stays in the view layer |
|---|---|---|---|---|---|
| `app/focus.rs` (`Origin`), `app/view/focus_pane.rs`, `ui/focus_pane.rs` (`PaneState`, `PaneSource`, `PaneMode`, `PaneRows`, `MatchPaints`) | `focus/focus_pane.rs` (`FocusPaneModel`) | `focus: FocusTabs`, `focus_rows`, `focus_longest`, `focus_find_*`, `find_history_*`, `pane_selection/selecting/has_content`, `current_line`, pane height/resize | `refresh_focus`, `extend_focus`, `goto_entry`, `goto_pane_row`, `set_current_line`, `switch/add/close_focus_tab`, `toggle_find_filter`, `on_focus_find_changed`, `flush_focus_find`, `focus_find_next/prev`, `record/step/pick/remove_find_history`, `toggle_focus_pane`, `start/update/finish_resizing_focus_pane`, `focus_pane_notice`, `match_counter_label` | `ScrollRows(pane)`, `SetText(find field)`, `Clipboard` | pane row painting, match highlights painting, `ResizeFocusPane` ghost, find field |
| `app/focus_window.rs` (`FocusWindowView`) | `focus/focus_window.rs` (`FocusWindowModel`) | `focus_window` open/closed flag; both windows read the same `FocusPaneModel` | `move_focus_to_window`, `move_focus_back`, `close_focus_window`, `set_search_text_from_window`, `set_focus_find_text_from_window` | `Effect::OpenFocusWindow`/`CloseFocusWindow` | the second OS window and its two inputs (**only other `Entity` in the app**) |
| `app/panels.rs`, `ui/floating_panel.rs` (`PanelKind`, `FloatingPanelState`, `PanelEdge`, `PanelGesture`) | `focus/panels.rs` (`PanelsModel`) | `floating_panels`, `panel_gesture` | `toggle_panel`, `toggle_filter_builder`, `panel_begin_move/resize`, `panel_gesture_move/end`, `close_all_panels` | dirty | panel chrome, drag ghosts `PanelDrag`/`PanelResizeDrag` |
| `app/context_layout.rs`, `ui/context_sidebar.rs`, `ui/inspector.rs`, `app/view/context_parts.rs` | `focus/context_sidebar.rs` (`ContextSidebarModel`, `InspectorModel`) | `context_sidebar` (core `ContextSidebarState`), `inspector_text`, inspector mode/fields | `drag_inspector_split`, `drag_context_width`, `reset_context_width`, `set_inspector_mode`, `inspector_fields`, `copy_inspector`, `toggle_context_section`, `reveal_context_section` | `Clipboard` | splitter drag, the read-only `EditorState` for the selected line (`inspector_editor`), section headers |

### 2.6 Task 3.7: Live, Remote, Remote Picker, Server dialog, Quick Connect, SSH import (dir `sources/`)

| GPUI source | Target module | State owned | Commands | Events out | Stays in the view layer |
|---|---|---|---|---|---|
| `app/live.rs` (`LiveRuntime`, deltas, `TopAnchor`), `app/live_more.rs` (`HoldInfo`), `app/view/live_status.rs`, `app/view/live_rows.rs` (new in P0.3) | `sources/live.rs` (`LiveModel`), `sources/live_status.rs` | `live: LiveRuntime`, follow/pause, window, source statuses | `start_live_pump`, `pump_live`, `sync_live_sources`, `toggle_follow`, `toggle_pause`, `set_live_window`, `rebuild_open_view_keeping_position`, `request_clear_file/all_files/current_file`, `set_full_read_limit`, `live_control_labels()` | dirty, `ScrollRows` (follow) | live action row buttons, break strip, status label tone colors |
| `app/remote.rs` (`RemoteUi`, `SecretPrompt`, `SignInDialog`, `DownloadState`), `app/remote_cache.rs`, `app/view/remote_dialogs.rs`, `app/view/connection_view.rs`, `app/connection_details.rs` | `sources/remote.rs` (`RemoteModel`), `sources/secret.rs`, `sources/remote_cache.rs`, `sources/connection.rs` | `remote: RemoteUi`, secret/sign-in/host-key dialogs (as `TextField`s), download options/state, per-server connection snapshot | `answer_sign_in`, `answer_host_key`, `submit_secret`, `cancel_secret_prompt`, `reconnect_server_sources`, `connect_button`, `download_file/space`, `open_cached`, `close_cached`, `connection_snapshot` | `Effect::Focus` | dialog layout, password field masking |
| `app/remote_picker.rs` (`RemotePicker`, `Staged`, `PickerTab`, `EditMember`), `app/remote_command.rs` (`CommandForm`, `PresetKind`), `app/globs.rs` (`GlobRuntime`), `app/view/command_views.rs`, remote part of `app/view/server_views.rs` (`render_remote_picker`) | `sources/picker.rs` (`PickerModel`), `sources/command_form.rs`, `sources/globs.rs` | `remote.picker`, command form inputs, glob watchers, `sidebar_globs` | `open_remote_picker`, `picker_open_dir/up/go_home/sort_by/toggle_file/add_typed/confirm`, `command_select_preset`, `command_add`, `open_remote_edit`, `stop/resume_watching_glob`, `apply_live_glob_edit` | `SetText`, `Focus`, `PickPaths` | list + breadcrumb rendering (nsh `virtual_list`) |
| `app/server_dialog.rs` (`ServerDialog`, `ServerFields`, `AuthKind`), `app/view/server_views.rs` (servers dialog + form), `app/view/server_list.rs` (`ListLayout`) | `sources/server_dialog.rs` (`ServerDialogModel`) | `server_dialog` + 8 `TextField`s, `ServerFields`, auth kind, jump host, `visible_server_form_errors` | `open_servers_dialog`, `new_server_form`, `edit_server_form`, `set_server_auth/group/jump`, `touch_server_field`, `save_server_form`, `test_server_connection`, `delete_server_from_dialog`, `forget_server_host_key` | `Focus`, dirty | form layout, error rows, server list tree |
| `app/quick_connect.rs`, `app/ssh_import.rs` (`ImportDialog`) | `sources/quick_connect.rs`, `sources/ssh_import.rs` | quick-login fields, import rows + group field | `picker_quick_connect(_text)`, `open_quick_login`, `quick_login_submit`, `open_ssh_import`, `toggle_import_row`, `apply_ssh_import` | `Focus` | dialogs |
| `app/full_read.rs` (`CopyRead`, `FullReadRequest`), `app/open_in_full.rs` (`OpenInFull`), `app/view/full_dialog.rs` | `sources/full_read.rs`, `sources/open_in_full.rs` | copy reads, dialog inputs (`start/to/name` `TextField`s), `EstimateState` | `start_full_read`, `pump_copy_reads`, `reload_copy`, `cancel_copy_read`, `request_open_in_full`, `confirm_open_in_full`, `estimate_open_in_full` | `Focus` | dialog layout |

### 2.7 Task 3.8: Settings, Log Format editor, columns, Command Palette, keymap (dir `settings/`)

| GPUI source | Target module | State owned | Commands | Events out | Stays in the view layer |
|---|---|---|---|---|---|
| `ui/settings.rs` (`SettingsSection`, rows) + `settings_search` field, `app/view_settings.rs` (after P0.3) | `settings/settings.rs` (`SettingsModel`) | `settings_section`, `settings_search`, density, `text_zoom`, `show_minimap`, theme, show-histogram/value-colors/syntax/search-highlight | `set_text_zoom`, `zoom_text`, `set_density`, `set_theme`, `set_show_*`, `toggle_*`, `rows_of(section)` returning `Vec<SettingRow>` | dirty | the dialog and row widgets; `Theme::apply` (view) |
| `app/formats.rs` (`FormatLibrary`), `app/format_editor.rs` (`FormatEditor`), `app/view/format_editor_view.rs` | `settings/formats.rs`, `settings/format_editor.rs` | `formats`, `format_editor` + 3 `TextField`s (name, template, globs), preview | `open_format_editor`, `edit_log_format`, `save_format_editor`, `jump_to_preview_line`, `set_space_format`, `set_file_format`, `duplicate/delete_log_format` | `Focus`, `SetText` | preview list, token highlight in the template field |
| `app/columns.rs` (`ColumnGroups`, `DetectedHint`), `app/line_config.rs` (`LineCache`), `app/view/columns_panel.rs`; `sync_log_name_column` (from `spaces.rs`, P0.3) | `settings/columns.rs` (`ColumnsModel`) | `line_cache`, `column_layout`, `columns_query` field, hint dismissed | `column_groups`, `set_column_shown`, `column_shown`, `detected_fields_hint`, `dismiss_detected_fields_hint`, `read_detected_fields`, `reread_if_config_changed`, `toggle_pin_column`, `start/update/finish_resizing_column`, `auto_fit_column` | dirty | column list rows, resize ghost `ResizeColumn` |
| `app/commands.rs` (`execute_command`), `ui/command_palette.rs` (`PaletteCommand`) | `settings/palette.rs` (`PaletteModel`) | `is_palette_open`, query field, filtered list | `toggle_palette_open`, `execute_command(Command)`, `list()` | `Focus` | palette popup |
| `app/keyboard.rs`, `app/shortcuts.rs`, `keymap.rs` (GPUI `Keystroke` conversion) | `settings/keyboard.rs` (`KeyRouter`, `DialogStack`), `settings/keymap.rs` (`KeymapModel`) | `keymap`, `keymap_path`, `keymap_recording`, `keymap_message`, dialog stack | `on_key(Key, Ctx) -> Handled`, `close_top_dialog`, `move_row_by_key`, `start/cancel_recording_shortcut`, `record_shortcut`, `remove_shortcut`, `reset_shortcuts` | `Effect::Focus` | `keymap.rs` (`Keystroke` <-> `Shortcut`), `keymap_record_focus` handle, nsh key event translation (4.10) |

### 2.8 Files touched per group (disjoint ownership)

Each group owns **exactly** these files; none appears twice. "Tests" are the files of section 3 plus the new cargo tests under `crates/log_core/tests/ui_model_<dir>_*.rs` (new files, so no collisions). `crates/log_gpui/src/...` paths are shortened to `app/`, `ui/`.

| Group | Source files owned (`crates/log_gpui/src/`) | New (core) | Test files owned |
|---|---|---|---|
| **P0** (prelude, serial) | `app/mod.rs`, `app/view/mod.rs`, `ui/mod.rs`, `lib.rs`, `ui/floating_panel.rs`/`ui/settings.rs`/`ui/focus_pane.rs` (type moves only), `keymap.rs`, `rope.rs`, `theme.rs`, `main.rs`, `ui/platform.rs`, `ui/main_view.rs`, `ui/mono.rs`; the splits in P0.3 | `ui_model/{mod,cx,text_field,viewport,scroll,clock,ports,testing}.rs`, `ui_model/<dir>/{mod,port}.rs` | `crates/log_gpui/tests/common/*` (kept), `crates/log_core/Cargo.toml` |
| **3.2** workspace | `app/{tabs,spaces,projects,persist,rename,workspace_items,loading}.rs`, `app/sidebar_settings.rs`; `app/view/{tab_bar,chrome,dialogs,status_bar}.rs`; `ui/{sidebar,sidebar_group,project_node,project_switcher,space_menu,menu_list}.rs` | `ui_model/workspace/**` | 17: `archive_cache_test`, `confirm_delete_test`, `dormant_tab_test`, `empty_canvas_test`, `file_load_test`, `new_space_dialog_test`, `reading_tail_test`, `row_placeholder_test`, `scratch_disk_test`, `scratch_index_test`, `static_live_kinds_test`, `static_space_test`, `status_bar_test`, `syntax_perf_test`, `view_index_golden_test`, `view_walks_test`, `warm_tab_test` (+ `tests/golden/*`) |
| **3.3** view | `app/{raw,raw_list,selection,text_select,marking,selection_menu}.rs`; `app/view/raw_view.rs`; `ui/{canvas,cells,selection_menu}.rs` | `ui_model/view/**` | 6: `frame_copies_test`, `marker_jump_test`, `raw_follow_test`, `raw_list_test`, `raw_scratch_stack_test`, `selection_menu_test` |
| **3.4** query | `app/{filter,search,highlights,go_to,color,text_paint,phrase_settings}.rs`; `app/view/{filter_panel,highlights_panel,color_bar,toolbar}.rs`; `ui/phrase_chips.rs` | `ui_model/query/**` | 14: `filter_change_test`, `filter_message_card_test`, `filter_pause_test`, `filter_scan_test`, `filter_value_list_test`, `filter_while_indexing_test`, `go_to_test`, `highlight_scan_test`, `scratch_color_bar_test`, `search_debounce_test`, `search_highlight_test`, `search_history_test`, `search_scan_test`, `text_highlight_test` |
| **3.5** histogram | `app/time_histogram.rs`, `ui/time_histogram.rs` | `ui_model/histogram/**` | `time_histogram_test` |
| **3.6** focus | `app/{focus,focus_window,panels,context_layout}.rs`; `app/view/{focus_pane,context_parts}.rs`; `ui/{focus_pane,floating_panel,context_sidebar,inspector}.rs` (after P0 type moves) | `ui_model/focus/**` | `context_sidebar_test`, `find_filter_test`, `find_history_test`, `focus_export_test`, `focus_pane_notice_test` |
| **3.7** sources | `app/{live,live_more,remote,remote_cache,remote_command,remote_picker,server_dialog,quick_connect,ssh_import,connection_details,full_read,open_in_full,globs}.rs`; `app/view/{server_views,server_list,remote_dialogs,full_dialog,connection_view,command_views,live_status,live_rows}.rs` | `ui_model/sources/**` | 18: `cached_remote_app_test`, `full_read_app_test`, `live_controls_test`, `live_incremental_test`, `live_remote_only_test`, `live_space_index_test`, `live_untimed_test`, `local_hold_menu_test`, `open_in_full_dialog_test`, `quick_connect_test`, `remote_cache_app_test`, `remote_edit_test`, `remote_picker_feedback_test`, `remote_picker_test`, `secret_retry_test`, `server_form_auth_test`, `server_form_test`, `ssh_import_ui_test` |
| **3.8** settings | `app/{view_settings,formats,format_editor,columns,line_config,commands,keyboard,shortcuts}.rs`; `app/view/{columns_panel,format_editor_view}.rs`; `ui/{settings,command_palette}.rs` | `ui_model/settings/**` | `columns_app_test`, `detected_field_test`, `detected_fields_hint_test`, `enter_steps_search_test`, `error_prone_keys_test`, `escape_dialogs_test`, `keymap_app_test`, `log_format_app_test`, `log_name_column_test`, `read_again_in_place_test`, `row_keys_test`, `tab_keys_test`, `text_zoom_test` |


### Overlap check (what could still collide)

* **Hard-shared, prelude only**: `app/mod.rs`, `app/view/mod.rs`, `ui/mod.rs`, `lib.rs`, `ui_model/{mod,cx,text_field,ports}.rs`, `crates/log_core/Cargo.toml`, `crates/log_gpui/Cargo.toml`, `tests/common/*`. A group that needs a new `Effect`/`FieldId`/`DialogKind` variant adds it to **its own** `ui_model/<dir>/mod.rs` `GroupEffect`/`GroupField` enum, not the shared one.
* **`ui/canvas.rs`** (3.3) is read by 3.4 (highlight paint), 3.8 (columns, zoom): they supply data through `QueryPort`/`SettingsPort` getters and never edit it.
* **`app/view/toolbar.rs`** (3.4) hosts buttons of 3.3 (`view-mode`, `raw-fold-all`), 3.5 (`show-histogram`) and 3.7 (follow/pause is in `live_status.rs`): other groups only keep their **command names** stable.
* **`app/view/dialogs.rs`** (3.2) renders new-space lists of remote files/commands that 3.7 produces: it reads them through `SourcesPort`.
* **`ui/settings.rs`** (3.8) lists live window/glob limits (3.7) and column/zoom options: it reads getters from the other groups' models (frozen by P0.4).
* `crates/log_gpui/Cargo.lock` / `Cargo.lock`: nobody adds dependencies; if one is needed, the prelude adds it.

## 3. Test files that use `VisualTestContext` / `TestAppContext`

76 files: 74 test files below + `tests/common/mod.rs` (`Harness`: `AppView` in a test window) + `tests/common/fake_live.rs` (`FakeLive`: live-source feeder; used by `live_incremental_test`, `live_space_index_test`, `live_untimed_test`, `search_debounce_test`, `time_histogram_test`). Both are replaced by the prelude (`ui_model::testing::{TestApp, FakeLive}`, step P0.5) and deleted in 3.9. Three more files use `TestAppContext` outside `tests/`: `examples/perf_probe.rs`, `examples/memory_budget_probe.rs`, `examples/view_memory_probe.rs` (replaced by nsh probes, task 4.13, not part of 3.2-3.8).

Replacement codes: **VM** = cargo test on the view-model through `TestApp` (no window, fake clock, `settle()` drains the `Inbox`); **NSH** = `nsh-testing` flow with fixtures in `tests/fixtures` (task 4.12); **MOVE** = already pure core logic, move unchanged to `crates/log_core/tests`; **DEL** = assertion about drawing that the native control guarantees. 372 `#[gpui::test]` fns in total; no test is dropped without a stated reason (the DELETE items are individual assertions, never a whole file). `UI-sim calls` = count of `simulate_*`/`debug_bounds` lines in the file.

Tests that cross a port (marked in notes) can only be completed once both groups merged: they are collected in the join step J of section 4.

### 3.2 window / sidebar / Project / tabs (17 files)

| Test file | `#[gpui::test]` | UI-sim calls | Replacement | Notes |
|---|---:|---:|---|---|
| `archive_cache_test.rs` | 4 | 0 | MOVE+VM | 6 plain `#[test]` fns only call `archive_cache::{unpack,sweep,..}`: move unchanged to `log_core/tests/archive_cache_test.rs` (no harness). The 4 `#[gpui::test]` fns (entry read from unpacked file, background unpack, damaged archive notice, leaving the tab stops unpacking) become `workspace::spaces`/`loading` cargo tests. |
| `confirm_delete_test.rs` | 5 | 0 | VM | `ConfirmAction` / `request_*` / `accept_confirm` on `WorkspaceModel`. The server cases (`DeleteServer`, forget host key) need 3.7 `ServerDialogModel`: port after 3.7 lands. |
| `dormant_tab_test.rs` | 7 | 0 | VM | Dormant/active reading in `TabsModel` + `LoadModel`; "tab strip tells dormant tabs" asserts a `TabItem.dormant` flag instead of a rendered tab. |
| `empty_canvas_test.rs` | 4 | 0 | VM+NSH | `empty_canvas()` becomes an `EmptyState` enum asserted in cargo test; the wording on screen is one nsh-testing smoke flow (open nothing / open empty space). |
| `file_load_test.rs` | 13 | 0 | VM | `LoadModel` (queue, progress, errors, rotate/replace breaks) against temp files; time via `Clock`. |
| `new_space_dialog_test.rs` | 31 | 40 | VM+NSH | 31 tests; ~40 `debug_bounds` calls. Wizard logic (kinds, steps, starting time, names, create) -> `NewSpaceModel` cargo tests. Tests named `*_scroll_and_*_stays_on_screen`, `*_is_drawn` (layout) -> nsh-testing layout flow or DELETE if the native scroll view guarantees it. |
| `reading_tail_test.rs` | 3 | 0 | VM | `reading_tail` of `LoadModel`. |
| `row_placeholder_test.rs` | 1 | 1 | VM | Rows read after the frame: `rows_reading` / `blocks_read_soon` become `RowsReadModel` counters; the `debug_bounds("row-placeholder")` assertion is DELETE (view only). |
| `scratch_disk_test.rs` | 8 | 4 | VM | Scratch file save/read/dormant; `flush_scratch_saves` is in 3.3 `raw.rs`: 3.2 writes against the frozen `RawPort`. |
| `scratch_index_test.rs` | 1 | 0 | VM | Index + markers of a Scratch file. |
| `static_live_kinds_test.rs` | 3 | 0 | VM | Session migration of old Log Space kinds (`session.rs` + notice). |
| `static_space_test.rs` | 7 | 0 | VM | Static file re-read on change (`LoadModel`). |
| `status_bar_test.rs` | 6 | 1 | VM | `status_bar_labels()` is already pure data: it becomes `StatusBarModel::labels()`. `format_count` test moves to `log_core/src/count.rs` unit tests. |
| `syntax_perf_test.rs` | 4 | 1 | VM | Perf guard on tab switch with Syntax Color: `#[ignore]` cargo test over `TabsModel` (feeds 4.13). |
| `view_index_golden_test.rs` | 3 | 0 | VM | Golden of the view index; keep `tests/golden/*` files, drive `TabsModel` + `filter_toggle_value` through the port. |
| `view_walks_test.rs` | 2 | 0 | VM | No-line-read guarantees of `ViewRows` refresh (counts of line reads); pure model assertions. |
| `warm_tab_test.rs` | 11 | 0 | VM | `WarmFiles` budget + warm tab reuse; live part uses `FakeLive` (3.7 port). |

### 3.3 Parsed View + Raw View (6 files)

| Test file | `#[gpui::test]` | UI-sim calls | Replacement | Notes |
|---|---:|---:|---|---|
| `frame_copies_test.rs` | 2 | 0 | VM | Arc sharing of `raw_sections`, `line_ref_of_entry` scan count. The `gpui_component::Rope` caret check is DELETE here (the rope is the view layer, `log_gpui::rope`); keep `raw_view::line_and_byte` unit test in core. |
| `marker_jump_test.rs` | 3 | 0 | VM | `jump_to_next/prev_marker` in `SelectionModel`; shortcut check -> 3.8 `keymap` default test. |
| `raw_follow_test.rs` | 4 | 2 | VM | Follow in Raw View via `RawViewModel::scroll_by` / `set_viewport`; `simulate_resize`/wheel become `set_viewport` / `scroll_by` calls. |
| `raw_list_test.rs` | 4 | 5 | VM+NSH | Share-no-copy and search-reveal -> VM. Mouse drag/click tests -> VM pointer API (`pointer_down/move/up(RawPos)`); hit-testing from pixels to `RawPos` -> nsh-testing flow. |
| `raw_scratch_stack_test.rs` | 6 | 2 | VM | Editor vs read-only list, collapse/expand all. Header `debug_bounds` assertion -> nsh-testing (or DELETE). |
| `selection_menu_test.rs` | 8 | 6 | VM | `SelectionTarget`, labels, filter-from-selection (calls 3.4 `FilterPort`); pointer events become explicit `on_parsed_right_click(target)` calls. 6 `simulate_*` uses are drag/right-click: cover once in nsh-testing. |

### 3.4 Filter / Search / Highlight / Go To (14 files)

| Test file | `#[gpui::test]` | UI-sim calls | Replacement | Notes |
|---|---:|---:|---|---|
| `filter_change_test.rs` | 4 | 0 | VM | Matches/highlights survive a Filter change; focus-pane part asserts through the 3.6 `FocusPort`. |
| `filter_message_card_test.rs` | 1 | 2 | VM+NSH | Single test: click on "Message" in the picker -> `pick_filter_column("message")` VM test; the click itself in the Filter nsh flow. |
| `filter_pause_test.rs` | 2 | 1 | VM | Pause/resume; "no chip row above the view" `debug_bounds` assertion is DELETE. |
| `filter_scan_test.rs` | 5 | 0 | VM | Scan generation/cancel; worker via `Cx::spawn_bg` and `TestApp::settle()`. |
| `filter_value_list_test.rs` | 1 | 4 | NSH | "1000 values build only the rows in sight" is a view-virtualization guarantee (`virtual_list`). Keep a VM test that `ValueListModel::window(range)` returns only that range; the layout/scroll test is an nsh-testing flow. |
| `filter_while_indexing_test.rs` | 1 | 0 | VM | Values-so-far from the index while reading (with 3.2 `LoadModel`). |
| `go_to_test.rs` | 12 | 4 | VM | 12 tests; `simulate_keystrokes("enter"/"escape")` -> `GoToModel::commit/close`; Escape routing itself is 3.8 `KeyRouter`. |
| `highlight_scan_test.rs` | 2 | 0 | VM | Highlight paint scan. |
| `scratch_color_bar_test.rs` | 9 | 7 | VM | 9 tests on `ColorBar` for a text selection in a Scratch editor; editor selection arrives via `TextField` selection (prelude), not `EditorState`. Bounds/clicks (7 `simulate_*`) -> nsh-testing smoke. |
| `search_debounce_test.rs` | 6 | 0 | VM | Debounce + scan generation with the prelude `Clock` (fake time replaces gpui executor clock). Uses `FakeLive` (3.7). |
| `search_highlight_test.rs` | 5 | 1 | VM | Search painting on/off in Bottom View and Raw View; the setting itself is a 3.8 `SettingsModel` field. |
| `search_history_test.rs` | 3 | 5 | VM | `simulate_keystrokes("up"/"down")` -> `step_search_history`; persistence with the project -> 3.2 session. |
| `search_scan_test.rs` | 2 | 0 | VM | Search by scan + rebuild. |
| `text_highlight_test.rs` | 8 | 2 | VM | Color bar scopes, Text Highlights, Value Colors; Alt-click = `scope: Everywhere` flag. |

### 3.5 Time Histogram (1 files)

| Test file | `#[gpui::test]` | UI-sim calls | Replacement | Notes |
|---|---:|---:|---|---|
| `time_histogram_test.rs` | 6 | 0 | VM+NSH | Bins/zoom/untimed/live lines -> `HistogramModel`; drag-sets-range and click-jumps use model coordinates (`mouse_down/drag/up(x_frac)`); the custom-draw hit-test goes in the nsh-testing histogram flow (design D6). Uses `FakeLive`. |

### 3.6 Bottom View / Floating Panel / context sidebar (5 files)

| Test file | `#[gpui::test]` | UI-sim calls | Replacement | Notes |
|---|---:|---:|---|---|
| `context_sidebar_test.rs` | 4 | 3 | VM | Width/splitter limits (`ContextSidebarLayout` already in core), collapsed sections, session defaults. `ctx-inspector-splitter` bounds test -> clamp assertions in VM. The two rule-form tests (`plus_again`, `enter_in_value_input`) call 3.4 `RuleFormModel`: move with 3.4 or after. |
| `find_filter_test.rs` | 13 | 0 | VM | 13 tests: Find filter narrows Bottom View and Raw View, per-tab state, reopen resets. Raw part via 3.3 port. |
| `find_history_test.rs` | 4 | 0 | VM | Find history (`find_history_at`/streak) with `TextField` ArrowUp/Down. |
| `focus_export_test.rs` | 3 | 1 | VM | `export_text` of the listed lines; copy uses `Effect::Clipboard`. |
| `focus_pane_notice_test.rs` | 6 | 1 | VM | `FocusPaneNotice` / `match_counter_label` strings. |

### 3.7 Live / Remote / Remote Picker / Server dialog / Quick Connect / SSH import (18 files)

| Test file | `#[gpui::test]` | UI-sim calls | Replacement | Notes |
|---|---:|---:|---|---|
| `cached_remote_app_test.rs` | 10 | 0 | VM | Remote Cache through `sources::remote_cache` (disk in temp dir). |
| `full_read_app_test.rs` | 8 | 0 | VM | Open in Full / Copy reads; background pump via `Cx` inbox. |
| `live_controls_test.rs` | 1 | 0 | VM | `live_control_labels()` -> `LiveStatusModel` (pure labels/tones). |
| `live_incremental_test.rs` | 5 | 0 | VM | Incremental batches == full refresh; uses `FakeLive`. |
| `live_remote_only_test.rs` | 2 | 0 | VM | Local vs remote items in mixed Live Space; Clear. |
| `live_space_index_test.rs` | 2 | 0 | VM | Level first seen live joins Filter values; `FakeLive`. |
| `live_untimed_test.rs` | 3 | 0 | VM | Untimed file lines added in place; `FakeLive`. |
| `local_hold_menu_test.rs` | 1 | 0 | VM | `hold_info` is `None` for local files. |
| `open_in_full_dialog_test.rs` | 2 | 4 | VM+NSH | Name-error text is VM state (`OpenInFullModel.name_error`); "said under the field" and "footer on screen" (`debug_bounds`) -> nsh-testing dialog flow or DELETE. |
| `quick_connect_test.rs` | 7 | 0 | VM | Quick Connect parse/save/agent fallback (`QuickConnectModel`). |
| `remote_cache_app_test.rs` | 2 | 0 | VM | Cache reuse on chosen-again file/command. |
| `remote_edit_test.rs` | 7 | 2 | VM | 7 tests: edit remote path/command/glob keeps place and markers. |
| `remote_picker_feedback_test.rs` | 3 | 0 | VM | Busy labels, added message, folder typing. |
| `remote_picker_test.rs` | 3 | 0 | VM | Picker state across servers, Live Globs (also `globs.rs`). |
| `secret_retry_test.rs` | 4 | 0 | VM | Secret prompt retry state machine. |
| `server_form_auth_test.rs` | 4 | 0 | VM | Server form auth kinds, test connection result (uses MemorySecrets). |
| `server_form_test.rs` | 5 | 0 | VM | `validate_all`, field-left errors (`blur` event on `TextField`), save. |
| `ssh_import_ui_test.rs` | 5 | 0 | VM | Import dialog state; name says "ui" but asserts model state only. |

### 3.8 Settings / Log Format editor / columns / Command Palette / keymap (13 files)

| Test file | `#[gpui::test]` | UI-sim calls | Replacement | Notes |
|---|---:|---:|---|---|
| `columns_app_test.rs` | 13 | 1 | VM | 13 tests: Detected Field columns, pin order, coverage, save/restore. |
| `detected_field_test.rs` | 2 | 0 | VM | logfmt pair scan (`extract::scan_kv`, core) + column on/off -> `ColumnsModel`. The pure `scan_kv` cases may move to `log_core/src/extract.rs`. |
| `detected_fields_hint_test.rs` | 4 | 0 | VM | Hint text, dismissed per Log Space. |
| `enter_steps_search_test.rs` | 4 | 2 | VM | `KeyRouter::on_key(Key::Enter, ctx)` with the focused field id in `ctx`; the "in another input leaves search alone" case needs `FieldId` focus (prelude). |
| `error_prone_keys_test.rs` | 1 | 1 | VM | No default shortcut for risky commands: assert on `Keymap::defaults()`, drop the key simulation. |
| `escape_dialogs_test.rs` | 8 | 3 | VM | `close_top_dialog` -> `DialogStack` in `settings::keyboard`; covers dialogs of 3.2 (new space, confirm), 3.7 (servers, picker, secret, host key): land after 3.7 or stub with the `DialogKind` enum frozen by the prelude. |
| `keymap_app_test.rs` | 5 | 1 | VM | Shortcut recording/removal; `Shortcut` is core already; palette label. |
| `log_format_app_test.rs` | 12 | 3 | VM | 12 tests: Log Format editor, globs, delete in use; 3 `simulate_keystrokes` -> commands. |
| `log_name_column_test.rs` | 2 | 0 | VM | Log Name column state (`sync_log_name_column`; the method sits in 3.2 `spaces.rs`: move it to 3.8 `columns`). |
| `read_again_in_place_test.rs` | 2 | 0 | VM | Detected-field toggle re-reads in place (`line_config.rs`). |
| `row_keys_test.rs` | 4 | 2 | VM | `move_row_by_key` in `keyboard.rs` -> `KeyRouter` + 3.3 `SelectionModel::move_by`. |
| `tab_keys_test.rs` | 2 | 1 | VM | Ctrl-Tab cycle / Cmd-9: `Command::NextTab` etc. executed by `execute_command`; tab effect is 3.2 `TabsModel::next_tab`. |
| `text_zoom_test.rs` | 2 | 1 | VM | Zoom steps/bounds, layout scaling of unmeasured columns (`ColumnLayoutState`, core). |

Summary by replacement: VM 66 files, VM+NSH 6, MOVE+VM 1, NSH 1. DEL appears only as single assertions (`debug_bounds` on layout) inside files listed above. `tests/common/*` (2 files): replaced by P0.5.

## 4. Parallelization plan

```
P0 (serial, one worktree)  ->  3.2 | 3.3 | 3.4 | 3.5 | 3.6 | 3.7 | 3.8  (7 worktrees, parallel)  ->  J (join)  ->  3.9
```

### 4.1 Prelude P0 (see section 1)

Deliverables: `ui_model` skeleton (`Cx`, `Effect`, `TextField`/`FieldId`, `Viewport`, `ScrollModel`, `Clock`, `TestApp`/`FakeLive`), `AppView` fields partitioned into `AppModel` sub-states, mixed files split (P0.3), seven frozen port traits (`OpenViewPort`, `RawPort`, `QueryPort`, `HistogramPort`, `FocusPort`, `SourcesPort`, `SettingsPort`) delegating to today's methods. Exit criteria: `cargo test -p log_gpui` unchanged green, `cargo tree -p log_core` has no `gpui`/`nsh`, app still runs. Estimated size: the largest single step of phase 2 (P0.2 touches nearly every `app/` and `ui/` file but mechanically).

#### 4.1a What P0 froze (as built; commits `205d9d6`, `aa00141`, `48eab59`, `63391a0` on the P0 branch)

Start from this, not from the sketches in 1.1-1.3: where they differ, this section wins.

**Common interface** (`crates/log_core/src/ui_model/`, gpui-free, `scripts/check_core_deps.sh` passes): `Cx<M>`, `Effect`, `GroupEffect`, `ListId`, `PickRequest`, `Inbox<M>`/`InboxSender<M>`, `Runtime<M>`, `Timers<M>`, `TaskHandle`, `Cancel`, `Spawner` (`ThreadSpawner`, `InlineSpawner`), `TextField`/`FieldId`/`GroupField`/`FieldEvent`, `Viewport`/`Rect`/`Point`, `ScrollModel`/`Align`/`RevealRequest`, `Clock`/`SystemClock`/`FakeClock`, `testing::{TestApp, TestModel, FakeLive, FakeSource, live_lines, sample_lines}` (feature `testing`, always built under `cfg(test)`), and one directory per group whose `mod.rs` holds empty `Field`/`List`/`Effect` enums that the group extends (never the shared enums in `cx.rs`/`text_field.rs`).

* `Cx<M>` is **generic over the model** (`notify`, `emit`, `now`, `spawn_bg(work, then)`, `after(d, then)`, `take_dirty`, `take_effects`, `runtime`). `log_gpui` has `pub type Cx = log_core::ui_model::Cx<AppModel>` (`app/model/mod.rs`). `spawn_bg`'s `then` is `FnOnce(&mut M, &mut Cx<M>, T)`; dropping the `TaskHandle` cancels (like a GPUI `Task`), `.detach()` lets it run.
* Shells drain `Inbox` (`drain()`, `set_waker`) and poll `Timers` (`next_due()`/`take_due(now)`); tests use `TestApp::settle()` / `advance(d)`, which do both with a `FakeClock`. `InlineSpawner` runs background work on the caller's thread so tests are deterministic.
* `TestApp<M: TestModel>` is generic too: a model plugs in with `TestModel { open(dir, cx), create_log_space(..), set_warm_tab_budget_mb(..) }`. `AppModel` does **not** implement it yet (it cannot create a Log Space without a `Context`): the first group whose tests need it (3.2, `create_log_space`) implements it when `AppModel` moves. `FakeLive` covers the file and line feeding; attaching a `FakeSource::handle()` to the live runtime is 3.7's.
* The legacy GPUI harness `crates/log_gpui/tests/common/*` is untouched and still used by all 76 files until 3.9.

**AppModel** (`crates/log_gpui/src/app/model/{mod,workspace,view,query,histogram,focus,sources,settings}.rs`): `AppView { model: AppModel, <19 gpui-only fields> }`, `AppModel { workspace, view, query, histogram, focus, sources, settings }`, each `<group>::State` a plain struct. **It stays in `log_gpui`** because its field types (`FilterScan`, `LiveRuntime`, `RemoteUi`, `FileLoad`, `RawViewState`, `HistogramState`, `FormatEditor`, ...) are still `log_gpui` types. Each group moves its `State` file and its types to `log_core::ui_model::<dir>` with its task; the join step J moves `AppModel` itself and makes `Cx` a core alias. Until then a group's `impl AppModel` code lives in `log_gpui/src/app/model/<its dir>.rs` (or beside its types), not in core.
* Fields that stay on `AppView` (they hold a GPUI type): `filter_ui`, `focus_scroll`, `tab_scroll`, `focus_window`, `focus_find_input`, `pane_bounds`, `search_input`, `settings_search`, `keymap_record_focus`, `scroll_handle`, `autoscroll_pointer`, `canvas_bounds`, `phrase_menu`, `color_picker`, `rule_search`, `inspector_editor`, `context_body_bounds`, `columns_query`, `focus_handle`.
* Rename rule used (mechanical, compiler-driven): `self.F` -> `self.model.<group>.F`, field name unchanged (so `self.model.workspace.view`, `self.model.focus.focus`, `self.model.histogram.histogram`).
* Ownership where the plan was ambiguous: `view: ViewData` -> workspace (3.2, as 2.1); `longest_row` -> view (3.3, as 2.2; its writer `find_longest_row` is 3.4's); `context_sidebar`, `inspector_text` -> focus (3.6); `entry_scans`, `entry_found`, `refreshes`, `applied_rows` -> workspace.

**File splits (P0.3)**: `view_settings.rs` -> `view_settings.rs` (3.8) + `sidebar_settings.rs` (3.2) + `phrase_settings.rs` (3.4); the three `toggle_*context_section` methods that were in `view_settings.rs` moved to `context_layout.rs` (3.6); `view/live_status.rs` and `view/live_rows.rs` (3.7); `stream_column_visible`, `sync_stream_column`, `log_name_column_visible`, `sync_log_name_column` moved to `columns.rs` (3.8). Methods moved verbatim; methods that were private and are used across the new boundary are `pub(super)`.

**Types moved to core so the port signatures name only core types** (re-exported at the old path): `Origin` -> `ui_model::focus`, `HoldInfo` -> `ui_model::sources`, `RawSection` -> `ui_model::view`. The P0.2 plan item "move `FloatingPanelState`/`SettingsSection`/`PaneSource`/... to the group dir" was **not** done: they are GPUI-side types and move with their group.

**Ports** (`ui_model/ports.rs`; each trait is `: WithCx`, and `cx` below is `&mut Self::Cx<'_>`: `ui_model::Cx<AppModel>` for `AppModel`, `GpuiCx` for `AppView`). Signatures are the legacy ones with `&mut Context<Self>` replaced by `cx`; **where legacy took a `Window` the port does not** (the model asks with `Effect::Focus`/`SetText`; `GpuiCx` carries the window). Names and signatures are final: a group fills in the `AppModel` impl in `app/model/<dir>.rs`, it does not edit the trait.

| Port (`AppModel` impl file, owner) | Methods |
|---|---|
| `OpenViewPort` (`model/workspace.rs`, 3.2) | `rows(&self) -> BoundRows<'_>` **real**, `rows_snapshot(&self) -> Vec<LogEntry>` **real**, `active_project(&self) -> Option<&Project>` **real**, `active_project_mut(&mut self) -> Option<&mut Project>` **real**, `active_space(&self) -> Option<&LogSpace>` **real**, `active_target(&self) -> Option<TabTarget>` **real**, `active_tab_is_log_file(&self) -> bool` **real**, `empty_canvas(&self) -> Option<EmptyCanvas>`, `schedule_session_save(cx)`, `persist_active_session(&mut self)`, `refresh_after_space_change(cx)`, `rebuild_open_view_keeping_position(cx)`, `read_rows_soon(rows: Vec<usize>, cx)`, `read_indexed_again_if_stale(&mut self) -> bool`, `active_file_ids(&self) -> HashSet<String>`, `file_id_of_entry(&self, usize) -> Option<String>` |
| `RawPort` (`model/view.rs`, 3.3) | `raw_sections(&self) -> Vec<RawSection>`, `forget_file(&mut self, &str)`, `forget_raw_state(&mut self, &str)`, `flush_scratch_saves(&mut self)`, `reparse_edited_scratch_files(&mut self)`, `reapply_markers(&mut self)`, `run_raw_search(cx)`, `raw_jump_next(cx)`, `raw_jump_prev(cx)`, `update_raw_highlights(cx)`, `note_recent_color(&mut self, HighlightColor)`, `toggle_view_mode(cx)` |
| `QueryPort` (`model/query.rs`, 3.4) | `apply_filters_and_refresh(cx)`, `apply_filter_change(cx)`, `apply_rows_appended(from: usize, cx)`, `sync_view_index(&mut self)`, `rebuild_space_index(&mut self)`, `jump_to_row(vis_pos: usize, cx)`, `jump_next_match(cx)`, `jump_prev_match(cx)`, `search_text_changed(cx)`, `find_matches(jump: bool, cx)`, `supersede_search_scan(&mut self)`, `record_search_history(cx)`, `activate_search(cx)` (no window), `text_highlights(&self) -> &[TextHighlight]`, `highlight_rules(&self) -> &[HighlightRule]`, `add_text_highlight(&str, HighlightColor, cx)`, `apply_bar_color(HighlightColor, everywhere: bool, cx)`, `drop_go_to_notice(&mut self)`, `open_go_to_line(cx)` (no window), `rule_form_add_custom(&str, cx) -> bool` |
| `HistogramPort` (`model/histogram.rs`, 3.5) | `refresh_histogram(cx)` |
| `FocusPort` (`model/focus.rs`, 3.6) | `refresh_focus(&mut self)`, `extend_focus(matches_before: usize, pass_before: usize)`, `goto_entry(usize, Origin, cx)`, `current_line(&self) -> Option<LineRef>`, `set_current_line(LineRef, Origin, cx)`, `line_ref_of_entry(&self, usize) -> Option<LineRef>`, `entry_of_line_ref(&self, &LineRef) -> Option<usize>`, `active_search_mut(&mut self) -> &mut SearchState`, `on_focus_find_changed(&str, cx)`, `flush_focus_find(cx)`, `focus_find_next(cx)`, `focus_find_prev(cx)`, `toggle_find_filter(cx)`, `toggle_focus_pane(cx)`, `toggle_filter_builder(cx)`, `adopt_view_selection(&mut self)`, `apply_current_line(cx)`, `copy_focus_pane_lines(cx)`, `save_focus_pane_lines(cx)`, `move_focus_to_window(cx)` (no window), `sync_search_input(cx)` (no window) |
| `SourcesPort` (`model/sources.rs`, 3.7) | `type TopAnchor` (GPUI: `live::TopAnchor`, which holds pixels; 3.7 defines it as plain numbers; the stub is `()`), `active_space_is_live(&self) -> bool`, `is_dormant_tab(&self, usize) -> bool`, `drop_unused_remote_caches(&mut self)`, `delete_copy_of(&mut self, &LogFile)`, `release_servers_without_open_tabs(&mut self)`, `top_row_anchor(&self) -> Option<Self::TopAnchor>`, `restore_top_anchor(&mut self, Option<Self::TopAnchor>)`, `hold_info(&self, &str) -> Option<HoldInfo>`, `toggle_follow(cx)`, `toggle_pause(cx)`, `request_clear_current_file(cx)`, `open_servers_dialog(cx)`, `copies_root(&self) -> PathBuf`, `archive_cache_root(&self) -> PathBuf`, `copy_dirs_in_use(&self) -> HashSet<PathBuf>`, `archive_dirs_in_use(&self) -> HashSet<PathBuf>` |
| `SettingsPort` (`model/settings.rs`, 3.8) | `text_scale(&self) -> TextScale` **real**, `sync_view_columns(&mut self)`, `sync_pane_columns(&mut self)`, `column_shown(&self, &str) -> bool`, `read_detected_fields(&mut self)`, `apply_log_formats(&mut self, &LogSpace)`, `wanted_formats(&self, &LogSpace) -> Vec<(String, Option<String>)>`, `line_config(&mut self) -> Arc<LineConfig>`, `unread_filter_notice(&self) -> Option<FocusPaneNotice>`, `execute_command(Command, cx)` (no window), `close_top_dialog(cx) -> bool` |

* "**real**" = implemented on `AppModel` over model fields only (one-liners); the legacy `AppView` method of the same name now delegates to it (single source). Every other `AppModel` method is `unimplemented!("owned by task 3.x: Port::method")`, so **a group's unit tests must not cross into a stubbed port** (join tests, step J). Nothing in the GPUI app calls a stub: the legacy `AppView` inherent methods still do the work.
* `AppView` implements all seven traits by delegating to its inherent methods (`app/ports.rs`; `GpuiCx<'a> { window, cx }` is its `Cx`). That impl pins the frozen signatures against real code at compile time and is deleted at step J; new code must not call the ports on `AppView`.
* Differences from 1.3: the five `Window`-taking methods above lost the argument; methods the code has without a `cx` (`persist_active_session`, `refresh_focus`, `extend_focus`, `adopt_view_selection`, `sync_view_index`, `rebuild_space_index`, `supersede_search_scan`, `drop_go_to_notice`, `apply_log_formats`, `read_indexed_again_if_stale`, ...) keep none. The re-grep that 4.5 asks for (hub ports under-specified) was not done beyond checking these 108 names against the code: a group that finds a missing cross-group call reports it for step J.

### 4.2 Parallel groups (each in its own worktree and branch off P0)

| Order hint | Group | Why it can run alone | Port stubs it will hit in tests | Join tests it defers |
|---|---|---|---|---|
| any | **3.5** histogram (smallest: 2 files, 1 test file) | reads `rows()` + times only; writes the time range through `QueryPort` | `QueryPort::apply_filter_change` | `time_histogram_test` drag -> filter narrows |
| any | **3.6** focus | state is self-contained; Raw/Find calls `RawPort` | `RawPort`, `QueryPort::find_matches` | `find_filter_test` Raw View case, `context_sidebar_test` rule-form cases |
| any | **3.8** settings | consumes only getters | `OpenViewPort`, `QueryPort`, `FocusPort`, `SourcesPort` (palette/keys call them) | `escape_dialogs_test`, `enter_steps_search_test`, `row_keys_test`, `tab_keys_test` (cross-group key routing) |
| any | **3.7** sources (largest: 13 app files, `live.rs`, `remote_picker.rs`, `server_views.rs` alone are about 4.2k lines; split into 3.7a live+full read+globs and 3.7b remote/picker/server dialog/quick connect/SSH import if two agents are free; files are disjoint, `RemoteUi` is the only shared type and moves with 3.7b) | calls 3.2/3.3 only through ports | `OpenViewPort` (117 call sites), `RawPort` (152) | `warm_tab_test` live part, `search_debounce_test` |
| any | **3.4** query | `filter/search/highlight/go_to` | `OpenViewPort`, `RawPort` (70 calls), `FocusPort` (20) | `filter_change_test` Focus part, `search_highlight_test` Raw part |
| any | **3.3** view | owns `rows`-adjacent raw state | `OpenViewPort` (48), `QueryPort` (13) | `selection_menu_test` filter/color cases |
| any | **3.2** workspace | hub; implements `OpenViewPort`; lowest risk if done early but must not block others, since the port is already frozen and delegating | `RawPort`, `SourcesPort`, `SettingsPort` | `confirm_delete_test` server cases, `warm_tab_test` |

All seven can start at the same time. If merge order matters (to minimise `unimplemented!` stubs seen by later groups), merge in the order **3.2, 3.3, 3.7, 3.4, 3.6, 3.8, 3.5**: it follows inbound-call volume (hubs first). Each group's PR is green on its own because (a) it moves only its own `impl AppView` blocks into `impl AppModel` in its own `ui_model/<dir>`, (b) other groups' functions are reached via the frozen ports, which still delegate to the legacy `AppView` until their owner merges, and (c) its own test files are converted in the same PR and the old GPUI file deleted.

### 4.3 Rules for the parallel agents (no-overlap contract)

1. Edit only the files listed for your group in section 2.8, your `crates/log_core/src/ui_model/<dir>/**`, your test files, and new `crates/log_core/tests/ui_model_<dir>_*.rs`.
2. Do not edit `app/mod.rs`, `app/view/mod.rs`, `ui/mod.rs`, `ui_model/{mod,cx,text_field,ports,testing}.rs`, `Cargo.toml`/`Cargo.lock`, `tests/common/*`. Missing need -> add it to your own dir; if it is truly shared, report it (it goes to the join step), do not fix it in place.
3. Cross-group calls only through the ports in 1.3; do not rename a port method (the signature is the contract).
4. Move code, do not rewrite it: copy bodies, replace `cx: &mut Context<Self>` with `cx: &mut Cx`, `cx.notify()` with `cx.notify()`, `Entity<InputState>` with `TextField`, `Bounds<Pixels>` with `Viewport`. Behaviour must stay identical; the converted test files are the proof (tasks 3.2-3.8 "Chuyển test").
5. GPUI `render_*` code stays in `crates/log_gpui` and only reads the model (task 3.9). Do not start `log_nsh` views here.

### 4.4 Join step J, then 3.9

After the seven merges: (1) replace each `unimplemented!` port stub with the real impl (already done by the owners) and delete the delegating `AppView` impls; (2) run the join tests listed above (cross-group), fix signature drift; (3) task 3.9: `AppView` keeps only GPUI-side handles; delete `crates/log_gpui/tests/common/*`, the three examples' `TestAppContext` use is left to 4.13; confirm `rg 'VisualTestContext|TestAppContext' crates/log_gpui/tests` is empty.

### 4.5 Risks specific to this plan

* **Hub ports under-specified.** The port lists in 1.3 come from a method-name heuristic over the call matrix (distinct names unique to one file); calls through helpers or by closure are not counted. P0.4 must re-grep before freezing and add missed methods.
* **`unimplemented!` stubs mask regressions** until J. Mitigation: ports delegate to the legacy `AppView` in the GPUI app, so the GPUI binary and the 76 legacy test files keep passing until each group deletes its own.
* **`TextField` fidelity**: GPUI's `InputState` carries cursor, selection, IME composition, and `sync_*_input` (value pushed back) and `search_input_dirty`-style render-time sync (`mod.rs`, `search.rs:sync_search_input`) rely on a window existing. The `Effect::SetText` path replaces them; nsh text input (4.7) will need the same.
* **Time**: `Instant::now` and gpui timers (500 ms session save, search/Find/time-range debounce) need `Clock`; tests that currently call `run_until_parked`/`advance_clock` need `FakeClock` in P0.5 or 3.4/3.2/3.5/3.6 tests will be flaky.
* **`ui/canvas.rs` (1796 lines)** is both the biggest paint file and tied to 3.3 and 3.8 (column resize); only the model-facing part (visible row window, layout state) moves in 3.3. The painter itself is rebuilt in 4.5, not ported.
* Method-ownership edge cases decided here and to re-check by their owners: `sync_log_name_column*` (3.2 -> 3.8, P0.3), `find_longest_row` (3.4), `rebuild_open_view_keeping_position` + `top_row_anchor` (3.7, but needed by `OpenViewPort`), `jump_to_row`/`select_view_row` (3.4 `search.rs`, called by 3.3/3.5/3.8), `apply_current_line`/`adopt_view_selection` (3.6, called by 3.2), `execute_command`/`close_top_dialog`/`handle_key_down` (3.8, dispatch into every group).
