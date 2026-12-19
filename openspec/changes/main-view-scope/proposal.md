## Why

The Main View has to show every line of the files (ADR-0008, ADR-0021). In a Logcat or a multi-service log most lines belong to apps and modules the user never reads (`chatty`, `BufferQueue`, a sidecar, a heartbeat): they bury the overview and fill the Live Window, the Remote Cache and memory. On 2026-12-19 the user set the model: the Main View is the overview of **what I care about**; the Focus (Bottom View) is for **one situation**; and **raw → Scope: a line that meets the Scope is kept and processed, a line that does not is not kept anywhere.** The `quick-hide-and-saved-filters` change in flight would make "Hide `chatty`" narrow only the Bottom View, the opposite.

## What Changes

Two layers, two names, two sections, never mixed:

- **Scope** (new) decides which lines are **kept**. It is tested on every line as it is read, before anything is stored; lines outside it are dropped (not in the index, Live Window, Remote Cache or memory). The Main View shows every kept line.
- **Filter** and **Search** decide which **kept** lines the **Focus** lists. They never narrow the Main View.

New:
- A **Scope** section above Filter: values of Filterable Columns shown or hidden (ADR-0024 rules) and **MESSAGE Custom Values** (typed texts, "contains", Show/Hide). Continuation Lines go with their Parent Line.
- **Widening** the Scope reads **re-readable sources** again (local files, Local Live Files, archives, Remote Files); **one-way streams** (Logcat, Remote Command, Terminal Log Space, Browser Console) only keep new lines from then on.
- **Narrowing** drops held lines now outside the Scope at once, with no confirmation; instead the **Scope and Filter sections each carry their own hint** (Scope: lines outside are not kept, files are read again, streams only get new lines; Filter: narrows only the Focus).
- A **Scope chip** on the Main View ("Scope · 3 hidden · 18 204 lines dropped"); **Show all lines** turns the Scope off from then on.
- **From a cell**: `Hide tag “chatty”` (Scope) and `Focus on tag “chatty”` (Filter); on selected MESSAGE text, `Hide lines containing …` and `Focus on lines containing …`.
- **Sources ticks are the Scope's SOURCE condition**: an unticked source's lines are not kept.
- **Saved Scopes** per Log Format (like Highlight Templates); a **default (★)** applies to new Log Spaces of that format from their first line.
- **Kept across restarts**: the Scope, and now the **Filter with its Time Range** (reverses ADR-0030). Search is not kept (Search History is app-wide).
- **MESSAGE Custom Values in the Filter too.**
- **Gutter** keeps a file's own line numbers (gaps where lines were dropped); one-way streams are numbered over kept lines.
- **Bookmarked kept lines** always show in the Focus, even when the Filter leaves them out.

**BREAKING (behaviour):**
- Lines outside the Scope are gone for one-way streams; Undo restores the condition, not those lines.
- Search Matches, error/warn counts, the Overview Ruler and Lens, navigation, Bookmarks, Compare, Copy as one file and the MCP tools see only kept lines.
- An unticked source is no longer read into the app (its lines are not kept).
- A Log Space reopened after a restart shows its last Filter.
- `quick-hide-and-saved-filters` is **amended**: its Hide/Show-from-a-cell and Saved Filters parts move here (Scope, Saved Scope, `Focus on`); it keeps only its Search History completion. Saved Filters for the Focus are left to another change.
- ADR-0040 partly supersedes ADR-0005, ADR-0008, ADR-0021 and ADR-0030.

Not in this change: Copy view settings, Saved Filters, Follow ID.

## Capabilities

### New Capabilities
- `main-view-scope`: the Scope as an ingest filter — its section, conditions (values, MESSAGE texts, sources), widening and narrowing per kind of source, the Scope and Filter hints, chip and Show all lines, from-a-cell Hide, Saved Scopes and default, persistence, line numbers and navigation, and that everything sees only kept lines.

### Modified Capabilities
- `log-filter`: the Filter narrows only the Focus over kept lines; it is kept with its Time Range across restarts; `Focus on …` from a cell; the Message card has Show and Hide; value lists from kept lines.
- `log-search`: Matches are found and counted on kept lines (replacing "lines the Filter shows").
- `focus-tab`: a Focus Tab lists kept lines passing Filter and Search, plus kept lines of Bookmarks.
- `selection-menu`: the Line Menu on a cell gets `Hide …` and `Focus on …`; the Selection Menu on MESSAGE text gets `Hide lines containing …` and `Focus on lines containing …`.

## Impact

- `log_core`: a Scope model beside `filter::FilterState`; a compiled `ScopeTest` run in the static load pass (`index`, `filter_index`) and in the Live batch worker (`live/`) before the Live Window and the Remote Cache writer; dropping held rows and compacting the index/cache; re-read on widening.
- `log_nsh`: Scope section (`right_dock.rs`), view bar chip, Scope and Filter hints, `marks.rs` menus, `live/sources.rs` (ticks write the Scope), Gutter numbering and notch (`grid.rs`), `view_nav.rs`, `focus_pane.rs`, Compare, Copy as one file, MCP tools, view state persistence (Scope and Filter).
- Stores: `saved_scopes.json` next to `highlight_templates.json`.
- Docs: `CONTEXT.md` (Scope, Saved Scope, Scope chip; Main View, Parsed View, Filter, Sources, Focus Tab, Bookmark, Live Window, Remote Cache reworded), ADR-0040, `quick-hide-and-saved-filters` trimmed.
