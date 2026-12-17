## Context

Today a Filter condition can only be set in the Filter section of the right dock (`right_dock.rs`: `filter`, `column_row`, `expanded`). Each column there already has a "Find or add value…" field that narrows its value checkboxes while the user types, so completion inside the Filter already exists. The model is `log_core::filter::FilterState`, which already offers `set_value(key, value, ValueState)`, `cycle_value`, `add_custom` and `clear_column`. The window edits it through `FilterHl::edit`. Undo for Filter changes exists too: `Undo::Filter { at, filter, from, to }`, made by `undo_point(w, v)` and recorded with `w.did(toast, undo)`, which "Clear all" and the Time Range's × already use.

The Line Menu is `Ws::lines_menu(n, at)` in `marks.rs`. It is opened from a whole row in `grid.rs:1021` and in `focus_pane.rs:1292`, so it does not know which cell was under the pointer.

The Highlight Template store (`hl_template_store.rs`, `highlight_templates.json`, keyed by `hl_template::FormatKey`) is the model for something app-wide, per Log Format, that lasts across restarts.

Search History (`history.rs`, `log_core::search_history`) keeps 20 entries per field, each a text plus its Regex Switch. Today its list opens only from the clock icon.

ADR-0005 removed the quick menu on values and all Filter presets. The `log-filter` and `selection-menu` specs carry that decision as "Line Menu SHALL NOT có mục lọc".

## Goals / Non-Goals

**Goals:**
- Hide or show a value from its cell in two clicks, in the Main View and the Bottom View, with Undo.
- Keep the Filter section the single place that holds and shows conditions.
- Saved Filters per Log Format that last across restarts and are applied only by hand.
- Completion from Search History while typing, without changing any key the fields already use.

**Non-Goals:**
- A field syntax in Search (`tag:x level:W`). Search stays text, and columns stay in Filter (ADR-0013).
- Filter items in the Selection Menu.
- Applying a Saved Filter automatically when a Log Space opens. Filter still opens empty after a restart.
- A process-name column (ADR-0007 still holds; see the adb-logcat change).
- Hiding a value whose column is not a Filterable Column (more than 1000 values). See Risks.
- Saved Filters per Project or per Log Space.

## Decisions

**1. The cell tells the menu its column.** Each cell of a Filterable Column in `grid.rs` and in the Bottom View's row in `focus_pane.rs` gets its own `on_context_menu`, which calls `lines_menu_at(n, at, Some(CellHit { key, value }))` and stops the event. The row's handler keeps calling `lines_menu(n, at)` for the gutter, the empty space and the cells of other columns. Two other ways were rejected:
- Working the column out from the pointer's x and the column widths. That duplicates the layout math the grid already does, and breaks with pinned columns and horizontal scroll.
- Using the Selection Menu. It needs selected text, and its spec forbids filter items.

The value passed is the cell's stored text, the same string the Filter's value list folds. A Continuation Line's cell has no value (it shows `_`), so it passes `None`.

**2. Hide and Show set a Value State. They do not cycle it.** `FilterState::set_value(key, value, Hide|Show|Off)` already exists, so the menu item is a direct set. Its label comes from `value_state(key, folded)`: when the value is already Hide, the item reads "Stop hiding …" and sets Off; the same goes for Show. The change goes through one helper, `filter_hl::set_from_cell(w, v, key, value, to)`, which:
- takes `undo_point(w, v)`;
- edits the Filter;
- adds the column to the section when it is missing (the list of columns shown in the section lives in `FilterHl`);
- clears the pause;
- calls `w.did("Hiding tag “chatty”", undo)`.

The view is the one the cell belongs to. A Bottom View cell uses the Filter of the Log Space shown above it.

**3. The sidebar is not opened.** The status bar chip already says "Filter" and opens the section. Opening the dock on every Hide would shift the layout under the pointer. When the section is already open, it scrolls to the column and expands it: `FilterHl` gets a `reveal: Signal<Option<String>>` that `right_dock::filter` reads once.

**4. Saved Filters live in a store shaped like the Highlight Templates.**
- `saved_filter_store.rs` holds `SavedFilterStore { by_format: BTreeMap<FormatKey, Vec<SavedFilter>> }`, where `SavedFilter { name, columns: Vec<(String, ColumnFilter)> }`.
- It is loaded with `log_core::fail::read_json` and written with `fs_util::write_atomic` to `saved_filters.json` in the config folder.
- `ColumnFilter` gains `Serialize`/`Deserialize` in log_core, holding only values and customs with their states.
- The store is one app-wide signal, like `HighlightTemplateStore`, so every window sees a save at once.
- A Highlight Template's `FormatKey` comes from the view's Log Format. Saved Filters use the same function, so a File View uses its Source File's Log Format, and lines without one use Auto-detect.

A Saved Filter is a copy of conditions, not a link. Changing the Filter afterwards never changes the Saved Filter: the user saves again under the same name to update it. This keeps "the Filter is the only state" true, and avoids a "modified ●" state as Highlight Templates have.

**5. Applying is replace plus Undo.** Applying a Saved Filter works in these steps:
- `FilterState::replace_columns(cols)` drops every column condition and keeps the Time Range, which is held in `TabView.time_from` and `time_to`, outside `FilterState`.
- Columns not detected in the view (`fh.columns`) are dropped first, and the toast counts them.
- Values that are not in the view's value list stay in the condition. `expanded()` then lists them above the detected values, so a value set but not yet seen in a Live Log Space is still visible and can be unset. The same list fixes the case of a value hidden from its cell that later leaves the Live Window.

The "matching" name in the summary is worked out by comparing the Filter's column conditions with each Saved Filter of the Log Format: a `computed`, cheap at a handful of filters.

**6. Delete and Replace have Undo.** `Undo` gains `SavedFilters { before: SavedFilterStore }`. The store is small (names and a few values), so a whole copy is simpler than one Undo variant per operation.

**7. Completion is ghost text, not a list.** The history list keeps its rule of opening only from its icon, and ↑/↓/Enter keep meaning previous/next Match and record. The newest entry with the same Regex Switch whose text starts with the typed text (compared in Unicode lowercase with the same helper Search uses) is drawn after the caret in `pal::TEXT_MUTED`. Tab and → at the end accept it. Esc hides it until the text changes. The field component needs a trailing "suffix" text drawn after the value; if nsh's `input()` has no such slot, the suffix is an absolutely placed text measured from the value's width (`text_metrics`). A dropdown that opens while typing was rejected: it would take over ↑/↓, which the Search spec gives to Match navigation.

**8. ADR-0036.** "Filter has shortcuts in the Line Menu and Saved Filters per Log Format". It partly supersedes ADR-0005: the quick menu returns, but only as a shortcut that writes into Filter, and named filters return per Log Format, never as a project-wide preset and never applied automatically. ADR-0005's reasons still hold: the Filter section remains the only place conditions are shown, and there is still no saved Search or layout.

## Risks / Trade-offs

- **A pid in a long Logcat often passes 1000 distinct values**, so `pid` stops being a Filterable Column and the menu offers nothing for it. → Accept for now. The app filter on the Logcat (`--uid`) covers "only my app". Raising the cap or a pid-specific condition is a separate ticket.
- **Hiding by an exact value misses near variants** (`chatty` vs `chatty2`). → The Filter section's "Find or add value…" makes a contains condition. The menu stays exact on purpose.
- **A per-cell context-menu handler on every visible cell** adds closures to each row. → Only cells of Filterable Columns get one, and the rows are virtualised, so this means a few hundred closures at most.
- **Saved Filters keyed by Log Format** are invisible in a Log Space whose Log Format differs, even when the columns are the same. → The same rule Highlight Templates use. Users already understand it from there.
- **The ghost suffix needs a field slot nsh may not have.** → Task 4.1 checks this first. The fallback is the measured overlay.
- **A Saved Filter applied in a Live Log Space whose column appears only later** has that condition dropped at apply time. → The toast says so. Applying again after the column shows up fixes it.

## Open Questions

- Should "Show" from a cell, when other values of that column are already Show, replace them ("show only this") rather than add to them? The spec follows Value State today: it adds (OR within a column). Revisit after use.
