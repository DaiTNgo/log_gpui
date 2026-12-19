## Context

What exists (main, 2026-12-19) and what this change leans on:

- **Compare** (ADR-0036, `log_core::compare`): `normalize(message) -> Normalized { text, values }` blanks UUIDs, hex of eight characters or more (and `0x…`), numbers with a unit touching them (`214ms`, `40%`, `10.0.0.1`), dates and times, each as `BLANK` (`∅`). Words that merely hold digits (`md5`, `5xx`, `v2`) are kept. It is pure and tested (`tests/compare_runs.rs`). Compare keys a line by (Source File, normalized message).
- **Bottom View** (ADR-0034, spec `bottom-view-layout`): a row of columns, each a tab row of groups (Focus Tabs, Bookmarks, Terminal, Inspector, OpenTelemetry). A group moves whole; per-group minimum widths.
- **Scope / Filter** (change `main-view-scope`, ADR-0040, *not in main*): the Scope narrows the Main View and is kept across restarts; the Filter and Search narrow only the Focus, inside the Scope. Both are `FilterState`-shaped; results are Roaring `RowSet`s; the Focus is `scope ∧ filter ∧ search ∨ bookmarks`.
- **Line Index / Scan** (`index::line_index`, `index::scan`): the app keeps offsets, not text (rule 43); anything that needs the text again runs a Scan, in parallel blocks of 10 000 lines, progressive, cancellable.
- **ADR-0014**: Live and Search work is incremental and off the UI thread; Live batches of 1 500+ lines are read on a worker.
- **Rule 19 / Continuation Line**: a Continuation Line takes its Parent Line's values; Filter counts only Parent Lines; lines before the first timestamp have no Parent Line and are always shown.
- **No MESSAGE cut** (user, 2026-12-13): rows never truncate MESSAGE to go faster.

Marked *(inferred)* below: choices the user has not stated, made here to keep the design whole.

## Goals / Non-Goals

**Goals:**
- One list that says, for each kind of message, how often, since when, until when and in what rhythm.
- From that list, remove noise from the overview, or look only at one kind, in one press each, with Undo.
- Same answer as Compare would give about "is this the same line": one normalizer.
- Work on a multi-GB file and on a busy Live Log Space without blocking the UI or holding text.

**Non-Goals:**
- Clustering similar patterns (Drain, edit distance) or blanking words that are not values (user names, paths, `key=value` values). See Open Question 1.
- Patterns across Log Spaces, or "new compared to another run" (Compare does that).
- Alerts, thresholds, notifications on a new pattern.
- A pattern as a Highlight Rule, a Search Term or an Overview Ruler lane.
- MCP tools for patterns (Open Question 6).

## Decisions

### D1. Patterns is a group of the Bottom View
A new group **Patterns**, one tab, no `+` (there is one list per Log Space), always there in every Log Space, like the Inspector. It is placed, moved, split and opened in a window like any group (ADR-0034); its minimum width is 360 (as a Focus Tab). Default place: in the first column, after Bookmarks (`Focus, Bookmarks, Patterns, Terminal, Inspector`). The Command Palette has "Patterns: Show" (opens the Bottom View on it); no default shortcut *(inferred)*.
- *Why the Bottom View:* the Bottom View is where the user looks at a part of the log while the Main View stays the overview; Patterns is one more way to look at the same rows, and it drives the Main View's current line as a Focus Tab does.
- *Alternatives:* a Side Panel in the right dock (rejected: the dock holds settings of the view — Filter, Columns, Highlights — not lists of lines, and is narrow for a pattern text); a mode of the Focus Tab ("group similar" like Chrome) (rejected: a Focus Tab lists lines with a Gutter, Focus Find and Line Selection; grouping would turn every one of those into a special case); a tab of its own beside the Log Space's tab like Compare (rejected: it would leave the view it drives).

### D2. What lines it counts
- By default Patterns counts the **Main View's rows**: every Parent Line in the Scope. That is the question "what is my overview made of", which is also where Hide pattern acts.
- A switch at the top, **Main View | Focus**, counts over the Focus instead: Scope ∩ Filter (with its Time Range) ∩ Search (no Find Filter, which belongs to one Focus Tab). This answers "group these errors" or "what happened in those five minutes". The switch is kept per Log Space for the run of the app, not across restarts (like the Filter) *(inferred)*.
- Changing the Scope, Filter or Search recounts from the per-pattern row sets (D7) without reading text.
- **Hidden patterns** (Hide pattern) are not in the Main View's rows, so they would vanish from the list; they are listed in a folded section at the end, "Hidden from the Main View (n)", counted over every held line, each with **Show again**. Otherwise the user could not see or undo them from here.

### D3. The key of a pattern
- The key is **the normalized MESSAGE of the Parent Line**, with the normalizer Compare uses, unchanged. One normalizer means Compare and Patterns agree on what "the same line" is, and its list of replacements is already fixed and tested.
- `normalize` moves from `compare.rs` to `log_core::pattern::normalize` (Compare calls it there). A version number goes with it; a Scope or Filter that holds pattern conditions written by another version still applies them by text (D6), and a change of version is called out in the ADR.
- **Not in the key:** LEVEL, MODULE, Source File *(inferred)*. The same text at INFO and at ERROR is rare, and the user asked for "this error appears 3 214 times", which is about the message. The row shows the **highest LEVEL** among its lines (so an ERROR pattern stands out and can be sorted first), and its tooltip lists the MODULEs and Source Files it comes from with their counts (at most 5, "+n more"). Compare keeps (Source File, message): it pairs lines of one file; Patterns groups across files on purpose. See Open Question 2.
- **Continuation Lines** are never a pattern of their own and are not counted: a stack trace is part of its Parent Line's message (rule 19). Hiding or focusing a pattern takes its Continuation Lines with it, as the Scope and Filter do (rule 19).
- **Lines before the first timestamp** (no Parent Line) are counted under their own normalized text but cannot be hidden: they are always in the Scope (rule 19). Their row says so instead of offering Hide.
- **A Chunked Record** is keyed by the whole record text the Reader Plugin gives (ADR-0037), on its first Chunk's line.
- **An empty message** is one pattern "(empty message)".
- The message is normalized **whole**, however long; nothing is cut to go faster (user, 2026-12-13). The cost is linear in its length.

### D4. What the list shows
One row per pattern, virtualized:

| Count | Level | Pattern | First | Last | When |
|---|---|---|---|---|---|
| `3 214` · 12% | ERROR | `retry ∅/∅ after ∅ for order ∅` | 10:02:11 | 10:41:55 | ▁▂▇█▃▁ |

- **Count** over what D2 counts, with its share of those lines (one decimal under 1%, "<0.1%").
- **Level**: the highest, colored like the Level Marker.
- **Pattern**: the text of the first line of the pattern in the counted rows, with each blank drawn as a muted `∅` chip over the value's place *(inferred: show `∅` rather than the first value, so the row reads as a template)*; the stored text is the same characters plus the chips, never rewritten (rule 30 is about the Main View; the pattern is a new thing, not a row). It is one line, never wrapped and **never cut**: the list scrolls sideways under a fixed Count/Level, as the views do. Hover shows the first line as stored.
- **First / Last**: the time of the first and last Parent Line of the pattern in the counted rows, in the Log Space's time form; with no timestamps, the line numbers.
- **When**: a sparkline of 32 buckets over the time span of the counted rows (Static: first to last line; Live: the Live Window's span, which moves). Bars are scaled per row (each pattern's own maximum), so its rhythm shows whatever its count; the tooltip says the bucket's time and count. Without timestamps the buckets are by row position.
- **Sort** by clicking a header: Count (default, most first), Level (highest first, then count), First (newest first, for "what started late"), Last (newest first, for "what is still happening"). Kept for the run of the app.
- **Find in patterns**: a field at the top that narrows the list by text (contains, case-folded like Search, over the pattern's text with blanks), so a list of thousands is usable. It never narrows the Main View or the Focus.
- A header line: "1 284 patterns in 4 210 577 lines" (and "counting… 38%" while the Scan runs).

### D5. Actions from a pattern
- **Select a row** (click, ↑↓): the Main View's current line goes to the **first** line of the pattern in the counted rows; the Inspector follows. Like every jump, nothing is narrowed (rule 41).
- **N / ⇧N** (and ⏎ / ⇧⏎) while the list has the keyboard: next / previous line of the selected pattern after / before the current line, wrapping with a note in the status bar. "3 of 3 214" shows beside the selected row.
- **Right-click menu** on a row:
  - **Hide pattern** → a pattern condition **Hide** in the **Scope**: its lines (and their Continuation Lines) leave the Main View. Toast "Hidden from the Main View: retry ∅/∅ after ∅…", ⌘Z undoes. `Show again` when hidden.
  - **Focus on pattern** → a pattern condition **Show** in the **Filter**: the Focus lists only its lines (opens the Bottom View's Focus Tab if no Focus Tab is in sight, as a first Filter condition does). `Stop focusing` when set.
  - **Go to first**, **Go to last**.
  - **Copy pattern** (the text with `∅`), **Copy first line** (as stored).
- The verbs match the Scope's (D4 of `main-view-scope`): **Hide** writes the Scope, **Focus on** writes the Filter.
- No "Search for this pattern": a Search Expression cannot say "any value here" without regex, and a generated regex would be a surprise in the Search field *(inferred)*.

### D6. Pattern conditions in the Scope and the Filter
- A **pattern condition** is a normalized text (with `∅`) and a Value State: **Hide** or **Show** (ADR-0024: a row passes when it meets one shown pattern, or none is shown, and no hidden one). Pattern conditions combine with the other columns' conditions by AND, as one more column would (rule 13).
- They appear in the Scope and Filter sections as one card, **Patterns**, listing each condition's text (one line, sideways scroll in the card's tooltip) with its state; a condition can be removed there. Patterns are not typed by hand: they come from the Patterns group.
- A pattern is **not a Filterable Column**: it may have far more than 1000 values, and its values are not listed as checkboxes. Only the patterns the user acted on are in the card.
- **Persistence:** the Scope keeps its pattern conditions across restarts with the rest of it; the Filter drops them on restart as it drops everything else. A condition is kept by its text, so it still applies after the file grows or the app restarts; a condition whose pattern has no line yet stays and matches nothing. Saved Scopes (per Log Format) can carry pattern conditions: noise like a heartbeat is the same in every log of that format.
- **Scope chip:** a hidden pattern counts as one hidden condition ("Scope · 3 hidden").

### D7. How it is counted (performance)
- **Lazy.** Nothing is computed until the Patterns group is first shown in a Log Space, or a pattern condition must be applied (a Scope restored with one). Then a **Scan** (`index::scan`) reads the Parent Lines' messages again, in parallel blocks, nearest the current line first, and normalizes them. Indexing is not slowed for users who never open Patterns *(inferred: the alternative of normalizing during Indexing costs every open)*.
- **Model per Log Space:** a pattern table (hash of the normalized text → pattern id), and per pattern: a `RowSet` of its Parent Lines' rows, the highest level, the first line (for the text), and module/file tallies capped at 6 entries. **No message or normalized text is kept** per pattern beyond the first line's place: the text is read again when the row is drawn, as every view does (rule 43). The hash is 64-bit; a collision would merge two patterns and is accepted (about 1 in 10⁹ at 10 000 patterns).
- **Counting over the Scope or the Focus** is `|pattern_rows ∧ counted_rows|` per pattern, Roaring AND with cardinality only — no text read. First/Last are the first and last row of the intersection; the sparkline walks the intersection's rows and reads their time from the Line Index. Done on a worker, at most 4 times a second, after a 100 ms pause after a Scope/Filter/Search change (as ADR-0014's pause).
- **Next / previous** use `RowSet` rank/select on the intersection: O(log n).
- **Hide / Focus on** need no Scan: the Scope's or Filter's row set is AND-NOT / AND with the union of the conditions' `RowSet`s. A restored condition whose pattern is not counted yet waits for the Scan; until then the Scope chip says "applying…" and the Main View shows the rows as before (no flash), as the Scope does for MESSAGE texts.
- **Cap:** at most **10 000 patterns** per Log Space *(inferred number)*. Lines of a pattern not seen before the cap go to one row **"Other messages"** (not hideable), and the header says "Stopped at 10 000 patterns: this log has too many distinct messages". The cap bounds the table and the list; the per-row cost stays ~2–4 bytes per Parent Line in Roaring sets.
- **Rows renumbered** (Row Order switch, a rebuild): the per-pattern sets are rebuilt from a per-line pattern id kept beside the Line Index for each file (u32 per Parent Line while Patterns is in use, dropped with the Warm Tab), without reading text. *(inferred: to be checked against how `filter_index` maps file lines to view rows, task 2.4.)*
- **Index Cache:** pattern ids are not written to the Index Cache in this change (Open Question 5).
- **Memory budget:** the per-line ids and sets count in the tab's memory like the Filter's sets, and go when the tab goes Dormant.

### D8. Live Log Spaces
- Lines of a Live batch are normalized on the worker that reads the batch (ADR-0014), only while the Log Space's patterns are being kept (D7 lazy). New patterns are added; counts, Last and the sparkline update with the next refresh (≤ 4/s). The list keeps its selection and scroll; a row moving because of the sort does not move the selected row out of sight *(inferred)*: while the pointer is over the list, the order holds and a "Re-sort" chip shows.
- Lines leaving the Live Window are removed from their pattern's set; a pattern with no line left is removed from the list unless a condition names it. First moves forward.
- **Pause** stops the list as it stops the Bottom View.
- After a **Break**, nothing special: the sparkline shows the gap.

### D9. "New since…"
- Yes, in this change, as the simplest form: a **New since** field in the Patterns header takes a time in any form Go to Time reads (`10:05`, `-15m`, a full date). Patterns whose **first** line in the counted rows is at or after it get a **New** badge; **Only new** narrows the list to them.
- One-press choices in its menu: **Since this tab was opened** (Live Log Space; the moment the tab started reading), **Since the last Break**, **Since the current line**.
- Not kept across restarts *(inferred)*.
- *Why:* "what started after the deploy" is the second question after "what is noisy"; the first-seen time is already known per pattern, so it costs a comparison. *Alternatives:* compare against a Run (rejected: Compare does that); highlight new patterns in the Main View (rejected: a new paint layer; the user can Focus on the pattern).

### D10. The normalizer is shared, its list stays fixed
- Compare's replacements stay exactly as they are; Patterns does not add its own. A change to the list (Open Question 1) would change both, would be tested on both, and bumps the version (D3).

## Risks / Trade-offs

- [Words that are values but not numbers (user names, paths, quoted strings, `id=abc`) make many patterns of one message] → the 10 000 cap and "Other messages" keep it bounded and say so; Find in patterns helps; Open Question 1 decides whether to blank more.
- [Normalizing makes two different messages one pattern (`took 5ms` vs `took 5s`)] → the same trade-off Compare accepted; hover shows the first line as stored, Focus on pattern lists every line.
- [A hidden pattern hides an ERROR the user needs] → the Level column shows the highest level before hiding; the hidden section stays listed with its count; Undo; the Scope chip.
- [First Scan on a multi-GB file takes seconds] → progressive (counts grow, "counting… 38%"), nearest-first, cancellable when the tab is left (as any Scan); a Live Log Space only scans its Live Window.
- [Memory on 100M-line files] → ~2–4 bytes per Parent Line plus u32 ids while in use; dropped with the Warm Tab; Open Question 5 for persistence.
- [Depends on an unmerged change] → Hide pattern needs the Scope; task 1.1 orders the work.
- [Hash collision merges patterns] → accepted at 64 bits.

## Migration Plan

- No stored state changes until a pattern condition is written; an older app reading a Scope with a pattern condition ignores that condition (the Scope's store skips unknown kinds) *(to confirm against the Scope's serde, task 1.1)*.
- `bottom_view.tsv` gets one more group id. A file written before Patterns existed puts Patterns in the first column after Bookmarks; an older app reading a new file drops the unknown group *(to confirm, task 4.1)*, the others keep their places.
- Rollback: remove the group; pattern conditions are skipped.

## Open Questions

1. **Blank more than Compare does?** Measured in `measurements.md`: Compare's normalizer alone already folds most logs (4 348 lines → 57 patterns, 171 261 → 7 088). `key=` values and URLs/paths are the misses with little over-merging; quoted strings and words with digits over-merge names. Proposed: add `key=` values and URLs/paths to the shared normalizer (Compare too, with its tests), keep quoted strings and words with digits as they are. To be decided by the user.
2. **LEVEL (or MODULE) in the key?** Proposed: no; the row shows the highest level and the modules in the tooltip. Alternative: key by (LEVEL, message) so an INFO and an ERROR of the same text are two rows that can be hidden apart.
3. **Default counted lines**: Main View (proposed) or Focus? And should the switch be kept across restarts?
4. **Show the first value instead of `∅`** in the pattern text? `∅` reads as a template; values read as a real line.
5. **Keep pattern ids in the Index Cache** so a second open of a GB file does not Scan again? Needs a cache format bump; proposed later, after measuring the first Scan.
6. **MCP**: an agent tool `list_patterns` (count, level, first/last, text) would let agents triage noise. Proposed as a follow-up (ADR-0025 lets agents do what the user can; Hide pattern would follow the Scope's rule there).
7. **Overview Ruler**: show the selected pattern's lines in a lane while a row is selected? Proposed no (the sparkline and N / ⇧N cover it, the ruler keeps four lanes).
