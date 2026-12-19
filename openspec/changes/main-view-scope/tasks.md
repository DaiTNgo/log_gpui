## 1. Check and measure

- [ ] 1.1 Confirm in `grid.rs` / `live/sources.rs` whether unticking a source narrows the Main View today or only the Bottom View; note the result in design.md D5
- [ ] 1.2 Confirm `log_core::filter` handles a Custom Value on `message` with Show and Hide, and that a Continuation Line is tested by its Parent Line's message
- [ ] 1.3 Probe (ignored test, like `row_set_probe`): build a Scope set from value conditions on 10M rows and from one MESSAGE text; record the times in design.md D13

## 2. Model (log_core)

- [ ] 2.1 Add `Scope` beside `FilterState` (same `ColumnFilter` and pass rule, no Time Range, a `paused` flag), with serde for the view state
- [ ] 2.2 Evaluate a Scope into a `RowSet` through `filter_index` value ids, and MESSAGE texts through the Search scanner, off the UI thread and progressive
- [ ] 2.3 Main View position ↔ row mapping through the Scope set (`get`, `rank`), and "nearest row in the Scope after" for navigation
- [ ] 2.4 Focus rows = Scope ∧ Filter ∧ Search ∨ Bookmark rows, with Roaring operations; Filter value lists from rows in the Scope
- [ ] 2.5 Live: test new batches against the Scope on the batch worker; re-test held lines on a Scope change
- [ ] 2.6 Unit tests: pass rule, MESSAGE with Continuation Lines, lines before the first timestamp, pause, Focus composition, Live append

## 3. Main View and navigation (log_nsh)

- [ ] 3.1 `grid.rs` draws rows through the Scope set; while paused, rows outside it are muted with a faint Gutter mark
- [ ] 3.2 Gutter notch with "N lines outside the Scope" between rows of one file
- [ ] 3.3 Keep the current line on a Scope change, else the nearest row in the Scope after it; keep the old Scope drawn until the new set is ready
- [ ] 3.4 Go to line (outside → next in Scope + toast with Show all lines), Go to time, Next/Previous Error, Warning, Break, Bookmark, Marker within the Scope
- [ ] 3.5 Overview Ruler, Ruler Lens, status bar error/warn counts, time histogram, Time Gap, Time Delta over the Scope (lanes: Scope ∩ Filter)
- [ ] 3.6 Search Matches found, marked and counted in the Scope (all lines while paused)

## 4. Scope section, chip and menus

- [ ] 4.1 Context sidebar order Scope, Filter, Highlights, Columns; Scope section with its own columns, Message card (texts, Show/Hide) and Sources card; headers "what the Main View shows" / "what the Focus lists"
- [ ] 4.2 Filter's Message card in the native shell (texts, Show/Hide)
- [ ] 4.3 Scope chip on the Main View's view bar ("Scope · N hidden · P% of lines", "Scope paused"); opens the section; Show all lines in chip, header and Command Palette
- [ ] 4.4 Line Menu on a cell: "Hide …" (Scope) and "Focus on …" (Filter, opens the Bottom View), with Stop… labels, toasts and Undo; cells report their column on right click
- [ ] 4.5 Selection Menu on text in a MESSAGE cell: "Hide lines containing …" and "Focus on lines containing …"
- [ ] 4.6 Sources ticks write the Scope's SOURCE condition; both places show one state; move a session's Filter SOURCE Hide into the Scope on load
- [ ] 4.7 Undo steps and toasts for every Scope change; Clear all keeps source ticks

## 5. Persistence and Saved Scopes

- [ ] 5.1 Save the Scope with each Log Space's and File View's state; Source File Shown Alone uses the Log Space's Scope; pause not saved
- [ ] 5.2 `saved_scope_store.rs` and `saved_scopes.json` keyed by `FormatKey`; save, apply (replace, keep SOURCE, drop missing columns with a count), overwrite, rename, delete, all undoable
- [ ] 5.3 Default Saved Scope (★) per format applied to a new Log Space of that format; chip from the first frame
- [ ] 5.4 Agents may not change Saved Scopes (Command registration test)

## 6. Focus, Bookmarks and other users of the rows

- [ ] 6.1 Bookmarked lines always listed in Focus Tabs (muted, "Kept by Bookmark N", "+M bookmarked" in the Find bar; Find Filter still narrows)
- [ ] 6.2 Compare sides read Scope ∩ Filter
- [ ] 6.3 Copy as one file writes every held line and opens the new Static Log Space with the same Scope; copy from a Main View Line Selection copies rows shown
- [ ] 6.4 Live: Follow, "New lines" and Watch count only rows in the Scope
- [ ] 6.5 MCP: Scope in `get_state`; `read_rows` and `search_rows` in the Scope with `scope: "all"`; Scope changes through Commands

## 7. Docs and the amended change

- [ ] 7.1 Trim `openspec/changes/quick-hide-and-saved-filters` to its Search History completion; remove its log-filter, selection-menu and saved-filter deltas and its ADR-0036 reference, pointing to this change
- [ ] 7.2 `CONTEXT.md`: add Scope, Saved Scope, Scope chip; reword Main View, Parsed View, Filter, Filterable Column (MESSAGE text cards), Sources, Focus Tab, Bookmark, Search, Overview Ruler, Copy as one file, Compare; drop rule 21's "no quick menu"
- [ ] 7.3 Finish ADR-0040 and add "Partly superseded by ADR-0040" to ADR-0005, ADR-0008 and ADR-0021
- [ ] 7.4 Separate change for Copy view settings (design D14)
