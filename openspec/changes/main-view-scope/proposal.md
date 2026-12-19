## Why

The Main View has to show every line of the files (ADR-0008, ADR-0021, CONTEXT "Filter": "the view always shows every line"). In a Logcat or a multi-service log most lines belong to apps and modules the user never reads (`chatty`, `BufferQueue`, a sidecar, a heartbeat), so the overview the Main View is there for is buried. On 2026-12-19 the user said what the Main View is for: **a full overview of only what they care about**, set once and rarely changed. Narrowing for one situation stays the job of the Filter, in the Focus (Bottom View). Today only unticking a source in Sources comes close to the first, and the quick-hide change in flight (`quick-hide-and-saved-filters`) would make "Hide `chatty`" narrow only the Bottom View, the opposite of what the user wants.

## What Changes

Two layers, two names, two sections, never mixed:

- **Scope** (new) narrows the **Main View**: the apps, modules, sources and lines the user cares about. The Bottom View is always inside the Scope. "The Main View shows every line" now means every line **in the Scope**.
- **Filter** (and Search) narrow only the **Focus (Bottom View)**, as today. The Filter never narrows the Main View; the Scope is not a mode of the Filter.

New:
- A **Scope** section in the context sidebar, above Filter, with its own columns. A column condition is a value shown or hidden (the Value State rules of ADR-0024), and **MESSAGE** takes typed texts only ("contains", e.g. hide `heartbeat`).
- A **Scope chip** on the Main View's view bar whenever the Scope hides anything ("Scope · 3 hidden · 12% of lines"), which opens the section; **Show all lines** pauses the Scope for both views until turned back on.
- **Hide from a cell**: the Line Menu on a cell gets `Hide tag “chatty”` (writes the **Scope**) and `Focus on tag “chatty”` (writes the **Filter**, Show). One verb per layer.
- **Sources ticks become part of the Scope**: unticking a source is a Scope condition on SOURCE, shown in both places.
- **Saved Scopes** per Log Format (like Highlight Templates): named, kept across restarts, applied by hand; one may be the default (★) that a new Log Space of that format starts with.
- The Scope of a Log Space (and of a File View) is **kept across restarts**, unlike the Filter, because it changes rarely.
- **MESSAGE in the Filter too**: the Filter's Message card takes typed texts, Show or Hide (as the Scope's does).
- **Bookmarked lines always show in the Focus**, even when the Filter leaves them out, marked as kept by their Bookmark.

**BREAKING (behaviour):**
- A Search Match count, the status bar's error and warning counts, the Overview Ruler, Ruler Lens, Go to Line/Time, Compare and the MCP `read_rows`/`search_rows` now work on the lines in the Scope, not on every line of the files.
- `quick-hide-and-saved-filters` is **amended**: its "Hide/Show from a cell" and "Saved Filters" parts move here (as Scope and Saved Scope, plus `Focus on` for the Filter); it keeps only its Search History completion. Its ADR (numbered 0036 there, a number already taken twice) is replaced by ADR-0040.
- ADR-0040 partly supersedes ADR-0008 ("the view always shows every line"), ADR-0021 (Parsed View "always shows every line") and ADR-0005 ("no presets", "no quick menu").

Not in this change (direction only, see design): **Copy view settings** (Scope, Filter, Search, Highlight Rules as pasteable text), and Follow ID.

## Capabilities

### New Capabilities
- `main-view-scope`: the Scope of a view, its section, conditions (values and MESSAGE texts), chip and pause, hiding from a cell, Sources as Scope, Saved Scopes and the default one, persistence, and how the Main View, navigation, counts, Live lines and Undo behave inside it.

### Modified Capabilities
- `log-filter`: the Filter is stated to narrow only the Bottom View, inside the Scope; the Line Menu may write the Filter with `Focus on …`; the Message card has Show and Hide.
- `log-search`: Matches are found and counted on the lines in the Scope (replacing "lines the Filter shows").
- `focus-tab`: a Focus Tab lists the lines in the Scope that pass Filter and Search, plus the lines of Bookmarks.
- `selection-menu`: the Line Menu on a cell of a Filterable Column (or MESSAGE with selected text) gets `Hide …` (Scope) and `Focus on …` (Filter).

## Impact

- `log_core`: a Scope model beside `filter::FilterState` (same column-condition rules, its own state and store), the Scope's row set (`row_set::RowSet`) and the Main View's position ↔ row mapping; `space_view.rs` and `filter_index` evaluate it.
- `log_nsh`: `grid.rs` (rows through the Scope set, Gutter gap notch), `right_dock.rs` (Scope section above Filter), view bar chip, `marks.rs` Line Menu, `live/sources.rs` (ticks write the Scope), `focus_pane.rs` (Scope ∩ Filter ∩ Search ∪ Bookmarks), `ruler.rs`, `view_nav.rs`, `time_delta.rs`, Compare, Copy as one file, MCP tools.
- Stores: `saved_scopes.json` next to `highlight_templates.json`; the Scope saved with the Log Space's state.
- Docs: `CONTEXT.md` (new terms Scope, Saved Scope, Scope chip; Filter, Main View, Parsed View, Sources, Focus Tab, Bookmark reworded), ADR-0040, and the `quick-hide-and-saved-filters` change trimmed.
