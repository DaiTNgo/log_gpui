## Context

Today (CONTEXT.md, ADR-0008, ADR-0021):
- The **Main View** (the Parsed View, the Unified Canvas) shows every line of the files. The **Filter** narrows only the **Bottom View**: every Focus Tab lists the lines passing Filter and Search.
- The **Filter** lives in the Filter section of the right dock; it is not kept across restarts (Filter definition; ADR-0030 era); its model is `log_core::filter::FilterState` (Value State per value, ADR-0024; Custom Value "contains"; Time Range kept outside it in `TabView.time_from/to`).
- **Sources** (Live Log Space) ticks: unticked, a source's lines leave "the Main View and the Bottom View". As built (`log_nsh/src/live/sources.rs`), a tick is a Filter Hide on the SOURCE column; the grid itself draws every row (`grid.rs` uses the Filter only for the ruler and counts), so in practice the tick narrows the Bottom View. Task 1.1 confirms this.
- `log_core::filter` already accepts a Custom Value on `message` (tests in `filter.rs`), and `openspec/specs/log-filter` already has a "Thẻ Message" requirement, but the native shell's Filter section offers no Message card (`right_dock.rs` lists MESSAGE as "always shown" only).
- The Overview Ruler, its Lens and the status bar's error/warn counts follow the Filter (`ruler-density-and-lens`, in main).
- Row sets are Roaring bitmaps (`row_set::RowSet`, `roaring-match-sets`); a Log Space's rows are packed `(file, line)` in `index::view_rows::ViewRows`, read through the Line Index (`line-offset-index`).
- `quick-hide-and-saved-filters` (0/20 tasks done) proposes "Hide/Show from a cell" writing the Filter and "Saved Filters" per Log Format, with "Main View still has every line".

The user's decision (2026-12-19): the Main View is the overview of **what I care about**; the Focus is for **one situation**. "Every line" means every line in the Scope.

## Goals / Non-Goals

**Goals:**
- A clear two-layer model the user can say in one sentence: **Scope narrows the Main View; Filter and Search narrow the Focus, inside the Scope.**
- Remove noise from the overview in two clicks, from the cell, with Undo, and keep it across restarts.
- Always see that the Main View is narrowed, and see everything again in one click.
- Reuse the Filter's matching rules and the existing row sets and indexes; no second matching engine.

**Non-Goals:**
- A Scope on time. The Time Range stays in the Filter (it is situational: "the five minutes around the crash").
- Regex in Scope or Filter (ADR-0005 stands).
- Copy view settings (sharing) — direction in D14, its own change.
- Follow ID / "Search for this" — its own change; it opens a Focus Tab, so it fits the Focus layer.
- Changing how files are read, indexed or cached.

## Decisions

### D1. Two names, two sections, one rule each
- **Scope**: which lines the **Main View** shows. Rarely changed. Kept across restarts.
- **Filter**: which lines of the Scope the **Focus (Bottom View)** lists. Changed often. Not kept across restarts (unchanged).
- The context sidebar's sections become **Scope, Filter, Highlights, Columns**. Scope and Filter look alike (columns with value checkboxes) but each has its own header, its own columns and its own chip; the Scope's header reads "Scope — what the Main View shows", the Filter's "Filter — what the Focus lists".
- Internally both are `FilterState`-shaped (same `ColumnFilter`, same `passes`), held separately (`TabView.scope`, `TabView.filter`). Sharing the type keeps one set of matching rules (ADR-0024, rule 18, Unicode folding); the user never sees one as a mode of the other.
- *Alternatives:* a "pin to Main View" switch on each Filter condition (rejected: one condition with two meanings, exactly what the user asked to avoid); a Scope with its own query syntax (rejected: a second matching engine).

### D2. What a Scope condition can say
- Per **Filterable Column** (≤1000 values, ADR-0005): each Filter Value or Custom Value Off / Show / Hide, with ADR-0024's pass rule. "Keep only app A and B" is Show; "drop `chatty`" is Hide.
- **MESSAGE**: typed texts only ("contains", case-folded, no regex), each Show or Hide. A Continuation Line follows its Parent Line (rule 19): the Parent's message is what is tested, so a hidden heartbeat takes its stack lines with it, and a stack line is never cut from its parent.
- **SOURCE**: the Sources ticks (D5).
- **No Time Range** (Non-Goals).
- Lines before the first timestamp (no Parent Line) are always in the Scope, as rule 19 keeps them in the Filter.

### D3. The Scope chip and "Show all lines"
- Whenever the Scope hides at least one line, the Main View's view bar shows a chip: **"Scope · 3 hidden · 12% of lines"** (conditions counted per value; share of lines outside the Scope, rounded, "<1%" when tiny). Pressing it opens the Scope section. No chip while the Scope hides nothing.
- **Show all lines** (in the chip's menu, the section header, and the Command Palette "Scope: Show All Lines"): pauses the Scope; the Main View and the Focus see every line; lines outside the Scope are drawn **muted** with a faint gutter mark, so the user sees what the Scope hides; the chip reads "Scope paused". Pausing is not remembered over a restart (as the Filter's pause), and any Scope change applies it again.
- *Alternative:* put the chip in the status bar like the Filter's (rejected: the Scope changes what the Main View is, so it belongs on the Main View; the status bar keeps the Filter's chip for the Focus).

### D4. Hide from a cell: one verb per layer
The Line Menu on a cell of a Filterable Column (not a Continuation Line's `_`, not empty) gets two items:
- **`Hide tag “chatty”`** → Scope, Hide. (`Stop hiding …` when already hidden.)
- **`Focus on tag “chatty”`** → Filter, Show (opens the Bottom View if hidden, as a first Filter condition does). (`Stop focusing on …` when already shown.)
- On a MESSAGE cell with selected text, the Selection Menu gets `Hide lines containing “…”` (Scope, MESSAGE Hide) and `Focus on lines containing “…”` (Filter, MESSAGE Show).
- Each is one Undo step with a toast ("Hidden from the Main View: tag “chatty”"). The sidebar is not opened (as in quick-hide D3).
- No "Hide in Focus" item: hiding noise is a Scope job; a situational hide stays available in the Filter section.
- *Alternative:* quick-hide's Show/Hide writing the Filter (rejected by the user: noise must leave the overview).

### D5. Sources ticks are the Scope's SOURCE condition
Unticking a source writes Hide on its SOURCE value in the **Scope** (moved from the Filter). The Sources list and the Scope section show the same state; "2 of 3" stays on the Sources button; the Scope chip counts it. A Log Space that had a SOURCE Hide in its Filter (session state) loads it into the Scope once. *Alternative:* keep ticks separate (rejected: two places that hide lines from the Main View would need two indicators and two pauses).

### D6. Kept across restarts; Saved Scopes; default
- A Log Space keeps its Scope with its state (like its columns, ADR-0021), across restarts; a File View keeps its own (rule 20 pattern). A Source File Shown Alone uses the Log Space's Scope (as it uses its Log Format, ADR-0029).
- **Saved Scope**: a named copy of the Scope's conditions, per Log Format (`FormatKey` as Highlight Templates), in `saved_scopes.json`. Save, apply (replace + Undo), overwrite, rename, delete (Undo) from the Scope section header. SOURCE conditions are not saved (sources are per Log Space). Columns not in the view are dropped on apply, with a toast count; values not seen yet are kept and listed (quick-hide D5).
- One Saved Scope per format may be **default (★)**: a new Log Space reading with that format starts with it; the chip shows it at once, so nothing is hidden silently.
- **No Saved Filter** for the Focus in this change: the Focus is situational; revisit after use (Open Question 2).

### D7. Bookmarked lines in the Focus
A line in a Bookmark is listed in every Focus Tab even when Filter or Search leave it out, with a muted row and a Bookmark mark in its Gutter bar ("kept by Bookmark 2" on hover). It does not count in the Find bar's "N lines" (shown as "+3 bookmarked"). A Find Filter still narrows them (it is a find inside the tab). A bookmarked line **outside the Scope**: proposed to show it too, in both views, muted (Open Question 1).

### D8. Positions, line numbers and navigation
- The Main View lists the rows in the Scope in Row Order; a position is an index into the Scope set (`RowSet::get(i)`, `rank` for the reverse). Line numbers in the Gutter stay the stored line numbers, so gaps are visible in the numbers; where hidden lines sit between two shown rows of the same file, the Gutter draws a small notch (tooltip "41 lines outside the Scope").
- **Go to line N** on a line outside the Scope goes to the next row in the Scope and says "Line N is outside the Scope · Show all lines". **Go to time** goes to the first row in the Scope at or after the time (Late Line rule unchanged).
- Next/Previous Error, Warning, Break, Bookmark, Marker move among rows in the Scope.
- Selection and the current line: a change of Scope keeps the current line if still in the Scope, else the nearest row in the Scope after it.

### D9. Counts and pictures follow Scope, then Filter
- **Overview Ruler** and **Ruler Lens**: the vertical axis is the Main View's rows (the Scope). Lanes keep their rule "follow the Filter" from `ruler-density-and-lens`, now within the Scope (rows in Scope ∩ Filter).
- **Status bar errors/warnings**: Scope ∩ Filter.
- **Time histogram / time gap / Time Delta**: over the Main View's rows (the Scope).
- **Search**: Matches are found, marked and counted on rows in the Scope; the Focus lists Scope ∩ Filter ∩ Search (ADR-0012 "the whole view" = the whole Scope).
- **Filter value lists** are listed from the rows in the Scope (a value the Scope hides is not offered), so the Filter never offers a value that can show nothing. The Scope's own value lists come from every row.

### D10. Compare, Copy as one file, copy and export
- **Compare**: each side is the Run's lines in its Log Space's Scope ∩ Filter (it was "pass the Filter"), so noise hidden from the overview does not show as a difference.
- **Copy as one file** writes every held line (Scope and Filter do not count, as today) and the new Static Log Space starts with the same Scope, so nothing is lost and the view looks the same.
- Copy from a Main View Line Selection copies the selected rows shown (in the Scope), with their Continuation Lines. Export lines from a Focus Tab: unchanged.

### D11. Live Log Spaces
- Every line is still read and held (Live Window, Remote Cache) whatever the Scope: the Scope only decides what is drawn.
- New lines are tested against the Scope as they arrive (per batch, on the worker that builds the batch); Follow keeps the newest row **in the Scope** in sight; the "New lines" count and Watch count only lines in the Scope.
- Changing the Scope re-tests the held lines (D13).

### D12. Undo and agents
- Each Scope change (a value, a text, a tick, apply a Saved Scope, Clear all, pause) is one ⌘Z step with a toast; Saved Scope edits are undone as quick-hide D6 did for Saved Filters.
- **MCP (ADR-0025):** `get_state` reports the Scope (conditions, paused, rows in Scope / all rows); `read_rows` numbers rows as the Main View does (in the Scope) and takes `scope: "all"` to read every row; `search_rows` searches the Scope unless `scope: "all"`. The agent may change the Scope through Commands like the Filter (it may do what the user can), never Saved Scopes (as Highlight Templates, ADR-0030).

### D13. Performance
- Evaluating the Scope reuses the Filter's path: value conditions read the per-row value ids of `filter_index` (one pass, no text read); MESSAGE texts use the Search scanner (Unicode fold, off the UI thread, progressive like Search, ADR-0014). The result is a `RowSet` (≈2 bytes/row worst case).
- The Focus is `scope ∧ filter ∧ search ∨ bookmarks` with Roaring AND/OR — no extra scan.
- A Scope change is built in the background; the Main View keeps the old Scope until the new set is ready (no blank flash), then swaps keeping the current line (D8). Value-only changes on a 10M-row file should be a single bitmap pass (task 1.3 measures).
- Offset index, Line Index and Remote Cache are untouched: the Scope never changes what is read.

### D14. Direction: Copy view settings (separate change)
"Copy view settings" writes the Scope, Filter, Search (with its Regex Switch) and the Highlight Rules as one short text (TOML, with a header line naming the app and the Log Format) for a chat; "Paste view settings" (or pasting that text into the window) applies it to the current view with one Undo step, reporting columns it does not have ("Skipped: column `pid` not in this log"). No log lines are in the text. Built later on the same `ColumnFilter` serde as Saved Scopes.

## Risks / Trade-offs

- [A user forgets a Scope and thinks lines are missing] → the chip is always on the Main View while anything is hidden; Go to line says when a line is outside; a default Saved Scope shows its chip from the first frame.
- [Two look-alike sections confuse] → different headers with their target ("what the Main View shows" / "what the Focus lists"), the verbs Hide (Scope) and Focus on (Filter) everywhere, and the Scope above the Filter as the outer layer.
- [Counts change meaning (Matches, errors)] → documented as BREAKING; the chip makes the cause visible.
- [MESSAGE text conditions on huge files are a full scan] → off the UI thread, progressive, reused when only value conditions change.
- [Compare differences shift when the Scope changes] → Compare reads its sides when opened or updated, as now; the Scope is shown in its header.
- [Agents see fewer rows] → `scope: "all"` and the Scope in `get_state`.

## Migration Plan

- Session state: a Filter SOURCE Hide moves to the Scope (D5); everything else of the Filter stays (and is still dropped on restart).
- `quick-hide-and-saved-filters`: trim to its Search History completion (task 7.1); its log-filter/selection-menu/saved-filter deltas are superseded by this change.
- Rollback: an empty Scope behaves exactly as today's Main View.

## Open Questions

1. **Bookmarked lines outside the Scope**: show them anyway (muted, in both views) — proposed — or hide them with the Scope?
2. **Saved Filter for the Focus**: none in this change (proposed); add later if users keep rebuilding the same situational Filter?
3. **Default Saved Scope (★)** applied to new Log Spaces of its format: proposed yes; or never apply by itself?
4. **Show all lines** draws hidden lines muted (proposed) or simply shows them as normal rows?
5. **Filter value lists** taken from the Scope's rows (proposed) or from all rows?
