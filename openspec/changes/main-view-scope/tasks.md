## 1. Check and measure

- [ ] 1.1 Confirm in `grid.rs` / `live/sources.rs` what unticking a source does today (Main View, Bottom View, still read); note it in design.md D6
- [ ] 1.2 Confirm `log_core::filter` handles a Custom Value on `message` with Show and Hide, and find where the parser groups a Parent Line with its Continuation Lines in the static load pass and in the Live batch worker
- [ ] 1.3 Probe (ignored test, like `row_set_probe`): load 10M lines with no Scope, with value conditions, and with one MESSAGE text; record load time and memory in design.md D12

## 2. Scope model and ingest (log_core)

- [ ] 2.1 Add `Scope` beside `FilterState` (same `ColumnFilter` and pass rule, MESSAGE texts, SOURCE values, no Time Range, an `off` flag), with serde for the view state
- [ ] 2.2 Compile a Scope to a `ScopeTest` and run it per Parent Line group in the static load pass, so only kept lines enter the Line Index and the column/value detection
- [ ] 2.3 Run the `ScopeTest` in the Live batch worker before the Live Window and the Remote Cache writer, for every kind of source; count dropped lines per view
- [ ] 2.4 Classify sources as re-readable (local file, Local Live File, archive file, Remote File) or one-way (Logcat, Remote Command, Terminal Log Space, Browser Console)
- [ ] 2.5 Narrowing: drop held rows now outside the Scope at once (`RowSet` difference), compact the index and the Remote Cache in the background; return the dropped count for the toast
- [ ] 2.6 Widening: re-read re-readable sources in the background with the new Scope, progressive, keeping the current line; one-way streams only keep new lines
- [ ] 2.7 Unit tests: pass rule, MESSAGE with Continuation Lines, lines before the first timestamp, static load keeps only kept lines, Live batches drop at ingest, narrowing and widening per kind of source, dropped count

## 3. Main View, numbering and navigation (log_nsh)

- [ ] 3.1 Gutter: file-backed rows keep the file's line numbers; one-way streams number kept rows 1, 2, 3…; notch "N lines not kept (outside the Scope)" between rows of one file
- [ ] 3.2 Keep the current line on a Scope change, else the nearest kept row after it; draw the old rows until a re-read is ready
- [ ] 3.3 Go to line (not kept → next kept + "Line N is outside the Scope"), Go to time, Next/Previous Error, Warning, Break, Bookmark, Marker over kept rows
- [ ] 3.4 Check that the Overview Ruler, Ruler Lens, status bar counts, time histogram, Time Gap, Time Delta and Search read only kept rows (no extra work expected, as dropped rows are never there)

## 4. Scope section, chip, hints and menus

- [ ] 4.1 Context sidebar order Scope, Filter, Highlights, Columns; Scope section with its own columns, Message card (texts, Show/Hide) and Sources card; value lists from kept rows plus values with a condition; headers "which lines are kept" / "what the Focus lists"
- [ ] 4.2 Filter's Message card in the native shell (texts, Show/Hide); Filter value lists from kept rows
- [ ] 4.3 Scope chip on the Main View's view bar ("Scope · N hidden · D lines dropped", "Scope off"); opens the section; Show all lines in chip, header and Command Palette
- [ ] 4.4 Hints under the Scope and Filter headers (Scope: not kept / files re-read / streams only new lines, naming only the Log Space's kinds of source; Filter: narrows only the Focus); toasts with the dropped count
- [ ] 4.5 Line Menu on a cell: "Hide …" (Scope) and "Focus on …" (Filter, opens the Bottom View), with Stop… labels and toasts; cells report their column on right click
- [ ] 4.6 Selection Menu on text in a MESSAGE cell: "Hide lines containing …" and "Focus on lines containing …"
- [ ] 4.7 Sources ticks write the Scope's SOURCE condition (unticked: not kept; ticked back: re-read a Remote File); tooltip "Unticked: its lines are not kept"; move a session's Filter SOURCE Hide into the Scope on load
- [ ] 4.8 Undo steps and toasts for every Scope change; Clear all keeps source ticks

## 5. Persistence and Saved Scopes

- [ ] 5.1 Save the Scope with each Log Space's and File View's state and apply it before the first line is read on reopen; Source File Shown Alone uses the Log Space's Scope; "off" not saved
- [ ] 5.2 Save the Filter and its Time Range with each Log Space's and File View's state (reverses ADR-0030); its pause and the Search Expression not saved; test a restart restores them
- [ ] 5.3 `saved_scope_store.rs` and `saved_scopes.json` keyed by `FormatKey`; save, apply (replace, keep SOURCE, drop missing columns with a count), overwrite, rename, delete, all undoable
- [ ] 5.4 Default Saved Scope (★) per format applied to a new Log Space of that format from its first line; chip from the first frame
- [ ] 5.5 Agents: may change the Scope through Commands as the user does; may not change Saved Scopes (Command registration test)

## 6. Focus, Bookmarks and other users of the rows

- [ ] 6.1 Kept bookmarked lines always listed in Focus Tabs (muted, "Kept by Bookmark N", "+M bookmarked"; Find Filter still narrows)
- [ ] 6.2 A Bookmark or Marker line dropped by a narrowing shows "no longer held"
- [ ] 6.3 Compare reads kept lines that pass the Filter; Copy as one file writes kept lines and opens with the same Scope
- [ ] 6.4 Live: Follow, "New lines" and Watch count kept lines only
- [ ] 6.5 MCP: Scope and dropped count in `get_state`; `read_rows` and `search_rows` over kept rows

## 7. Docs and the amended change

- [ ] 7.1 Trim `openspec/changes/quick-hide-and-saved-filters` to its Search History completion; remove its log-filter, selection-menu and saved-filter deltas and its ADR-0036 reference, pointing to this change
- [ ] 7.2 `CONTEXT.md`: add Scope, Saved Scope, Scope chip; reword Main View, Parsed View, Filter (kept across restarts with its Time Range, Search not kept), Filterable Column (MESSAGE text cards), Sources (unticked: not kept), Live Window and Remote Cache (kept lines only), Focus Tab, Bookmark, Search, Overview Ruler, Copy as one file, Compare; drop rule 21's "no quick menu"
- [ ] 7.3 Finish ADR-0040 and add "Partly superseded by ADR-0040" to ADR-0005, ADR-0008, ADR-0021 and ADR-0030
