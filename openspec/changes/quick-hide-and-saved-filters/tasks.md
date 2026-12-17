## 1. Docs and decision

- [ ] 1.1 Write `docs/adr/0036-filter-has-shortcuts-in-the-line-menu-and-saved-filters-per-log-format.md`, partly superseding ADR-0005, and add a "Partly superseded by ADR-0036" note at the top of ADR-0005.
- [ ] 1.2 Update `CONTEXT.md`:
  - Line Menu: Hide and Show on a cell of a Filterable Column.
  - Filter: conditions are set in the section or from a cell; Saved Filters.
  - Selection Menu: unchanged, never filters.
  - New term **Saved Filter**.

## 2. Hide and Show from a cell

- [ ] 2.1 log_nsh `marks.rs`:
  - Add `CellHit { key, value }` and `lines_menu_at(n, at, Option<CellHit>)`.
  - `lines_menu` calls it with `None`.
  - When the column is a Filterable Column and the value is not empty, insert the Hide/Show group (with "Stop hiding" and "Stop showing" labels, value cut at 40 characters) between "Copy line" and "Bookmark".
- [ ] 2.2 `filter_hl.rs`: add `set_from_cell(w, v, key, value, to)`. It takes `undo_point`, calls `FilterState::set_value`, adds the column to the section when missing, clears the pause, and calls `w.did` with "Hiding/Showing/Stopped hiding <col> “<value>”".
- [ ] 2.3 `grid.rs`: give each cell of a Filterable Column its own `on_context_menu` that passes its key and stored value (`None` for a Continuation Line's `_`) and stops the row's handler.
- [ ] 2.4 `focus_pane.rs`: the same for Bottom View cells, using the Filter of the Log Space shown in the Main View.
- [ ] 2.5 `right_dock.rs`:
  - Add `FilterHl.reveal`. When it is set and the Filter section is open, scroll to that column and expand it.
  - `expanded()` lists set values that are missing from the detected values above the detected ones.

## 3. Saved Filters

- [ ] 3.1 log_core `filter.rs`:
  - Add Serialize/Deserialize on `ColumnFilter` (values and customs with their states).
  - Add `FilterState::columns_with_conditions()` and `replace_columns(Vec<(String, ColumnFilter)>)`.
  - Add unit tests for both, and for the round trip through JSON.
- [ ] 3.2 log_nsh, new `saved_filter_store.rs`:
  - `SavedFilterStore` keyed by `FormatKey`, with `load`/`save_to` (`saved_filters.json` next to `highlight_templates.json`) and `save(name)` (case-insensitive replace), `delete`, `list(key)` and `matching(key, &FilterState)`.
  - Add unit tests.
- [ ] 3.3 Make the store one app-wide signal, the way the Highlight Template store is; write the file after each change; add `Undo::SavedFilters { before }`.
- [ ] 3.4 `filter_hl.rs`: add `apply_saved(w, v, name)`. It drops columns not in `fh.columns` (counted in the toast), calls `replace_columns`, keeps the Time Range, clears the pause, and adds one Undo step.
- [ ] 3.5 `right_dock.rs`:
  - The Filter head gets a "Saved" button and menu: list with ✓, "Save as…", and a "Delete" submenu. With no Saved Filters, the menu says "No saved filters for <format>".
  - Add the inline name field: Enter saves, Esc cancels, empty names are refused.
  - The head summary shows the name of the matching Saved Filter.
- [ ] 3.6 Command Palette: add "Filter: Apply Saved Filter…" and "Filter: Save as…".

## 4. Completion from Search History

- [ ] 4.1 Check whether nsh's `input()` can draw a suffix after the value; if it cannot, draw a measured overlay (`text_metrics`). Record which one was used in design.md.
- [ ] 4.2 `history.rs`:
  - Add `suggest(which, typed, regex) -> Option<String>`: the newest entry with the same switch, starting with `typed` (Unicode lowercase), and longer than it.
  - Add unit tests: newest wins, regex mismatch, equal text.
- [ ] 4.3 `search.rs` and the Focus Find field:
  - Show the suffix while the caret is at the end, nothing is selected and the list is closed.
  - Tab and → accept it; Esc hides it until the text changes.
  - When there is no suggestion, Tab, →, ↑, ↓ and Enter keep their meanings.

## 5. Tests

- [ ] 5.1 Add a log_nsh UI test `tests/filter_from_cell.rs`. Open a Logcat-like file, then:
  - right-click a `tag` cell and choose Hide: the Bottom View loses those lines and the Filter section has the condition;
  - ⌘Z restores the lines;
  - "Stop hiding" sets the value back to Off;
  - a Continuation Line's cell and a MESSAGE cell show no Hide;
  - the same from a Bottom View cell.
- [ ] 5.2 Add a log_nsh UI test `tests/saved_filters.rs`:
  - "Save as…" "Quiet system", then change the Filter and apply "Quiet system": the conditions come back, the Time Range is kept, and the head shows the name;
  - a column absent from the view is left out, with the toast;
  - Delete and ⌘Z;
  - another Log Format does not list it.
- [ ] 5.3 Add a log_nsh UI test for completion: type `tim` with history `timeout`; the ghost shows; Tab completes; ↓ still goes to the next Match; a regex entry is not suggested while Regex is off.
- [ ] 5.4 Run only the tests above plus `--lib -- filter history` in log_nsh, and `-p log_core --lib -- filter`.
