## Context

What exists (main, 2026-12-19) and what this change leans on:

- **Compare** (ADR-0036, `log_core::compare`): `normalize(message) -> Normalized { text, values }` blanks UUIDs, hex of eight characters or more (and `0x…`), numbers with a unit touching them (`214ms`, `40%`, `10.0.0.1`), dates and times, each as `BLANK` (`∅`). Words that merely hold digits (`md5`, `5xx`, `v2`) are kept. It is pure and tested (`tests/compare_runs.rs`). Compare keys a line by (Source File, normalized message).
- **Bottom View** (ADR-0034, spec `bottom-view-layout`): a row of columns, each a tab row of groups (Focus Tabs, Bookmarks, Terminal, Inspector, OpenTelemetry). A group moves whole; per-group minimum widths.
- **Scope / Filter** (ADR-0040, accepted 2026-12-19; change `main-view-scope`): the Scope is applied **when a line is read**: a line outside it is dropped and stored nowhere (not in the Line Index, the Live Window, the Remote Cache or memory). Widening reads again what can be read again (local files, Remote Files); one-way streams (Logcat, Remote Command, Browser Console) only keep new lines from then on. The Filter and Search narrow only the Focus, over kept lines. **Both the Scope and the Filter are kept per Log Space across restarts.** Results are Roaring `RowSet`s.
- **Line Index / Scan** (`index::line_index`, `index::scan`): the app keeps offsets, not text (rule 43); anything that needs the text again runs a Scan, in parallel blocks of 10 000 lines, progressive, cancellable.
- **Drain** (He et al., 2017; used by Grafana Loki's pattern ingester, `pkg/pattern/drain`, and by Drain3): an online log-template miner. Lines go down a fixed-depth tree by their token count and first tokens, are compared with the templates in that leaf, and join the most similar one when enough tokens are equal; the positions that differ become a wildcard (`<_>` in Loki). Datadog's Pattern Inspector shows the values behind each wildcard with their counts.
- **ADR-0014**: Live and Search work is incremental and off the UI thread; Live batches of 1 500+ lines are read on a worker.
- **Rule 19 / Continuation Line**: a Continuation Line takes its Parent Line's values; Filter counts only Parent Lines; lines before the first timestamp have no Parent Line and are always shown.
- **No MESSAGE cut** (user, 2026-12-13): rows never truncate MESSAGE to go faster.

Marked *(inferred)* below: choices the user has not stated, made here to keep the design whole.

## Goals / Non-Goals

**Goals:**
- One list that says, for each kind of message, how often, since when, until when and in what rhythm.
- From that list, remove noise from the overview, or look only at one kind, in one press each, with Undo.
- Group messages whose variable parts are words too (`user bob logged in` / `user alice logged in`), not only numbers and ids, without hiding which values were grouped (D3, D11).
- Work on a multi-GB file and on a busy Live Log Space without blocking the UI or holding text.

**Non-Goals:**
- Changing Compare. Compare keeps its own normalizer and behaviour (ADR-0036); how Compare should show differences is its own change (D10).
- A user setting for how hard to group (Open Question 9).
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
- A switch at the top, **Main View | Focus**, counts over the Focus instead: Scope ∩ Filter (with its Time Range) ∩ Search (no Find Filter, which belongs to one Focus Tab). This answers "group these errors" or "what happened in those five minutes". The switch is kept per Log Space for the run of the app, not across restarts (like the Filter) (decided 2026-12-19, Open Question 3).
- Changing the Scope, Filter or Search recounts from the per-pattern row sets (D7) without reading text.
- **Hidden patterns** (Hide pattern) are dropped when read (ADR-0040), so they are not counted at all; they are listed in a folded section at the end, "Hidden by the Scope (n)", each with its template and **Show again**. Otherwise the user could not see or undo them from here. They show no count, since no line of them is kept *(inferred: the Scope chip's dropped count is per Scope, not per condition)*.

### D3. What makes two lines one pattern: mask, then Drain
Two steps, in this order, on the MESSAGE of each Parent Line (decided 2026-12-19: Drain in this change, not later).

**1. Mask.** Values that are values whatever the log are replaced by `∅` first, so Drain never spends its similarity on them:
- Compare's normalizer as it is (UUIDs, hex of eight characters or more and `0x…`, numbers with their unit, dates and times; `log_core::compare::normalize`, called, not changed).
- Plus two rules for Patterns only, measured in `measurements.md` (option B): the value after `name=` (letters, digits, `_`, `.`, `-`, starting with a letter or `_`; the value runs to whitespace or one of `, ; & ) ] }`, or to the closing quote when it starts with `"` or `'`; an empty value is left as it is), and URLs (`scheme://…`) and paths of two segments or more (`/api/v1/orders/52`, `~/x/y`, `./a/b`), a trailing `.` or `,` outside. A single segment (`/health`) is left.
- Words that merely hold a digit and quoted strings are not masked: Drain decides for them from the data.

**2. Drain.** The masked message is split into tokens on whitespace and fed to a Drain tree:
- The tree routes a line by its **token count**, then by its **first token** only (measured, task 2.3: routing by two tokens, Drain3's default, gives 3–5% more patterns and keeps `user bob logged in` and `user alice logged in` apart because their second tokens differ). A first token holding `∅` or a digit goes down a shared wildcard branch, as in Drain. At most 100 children per node; more go down the wildcard branch. 
- In the leaf, the line is compared with each template there: **similarity** = equal constant tokens at the same position ÷ token count; a wildcard of the template does **not** count as equal (Drain3's way). It joins the most similar template when the similarity is at least the **threshold 0.5**; else it starts a new template. Measured (task 2.3, `measurements.md`): counting wildcards as equal lets a template that grew general swallow anything of its length (on the desktop app's log, 24 templates of 60%+ wildcards holding 24 568 lines; with wildcards not counted, 2 holding 4 lines). 0.4 merges more and brings those back; 0.6 splits 20% more on the app log.
- Joining makes every position where the line and the template differ a wildcard. A template only ever becomes more general; it never splits.
- Wildcards from masking (`∅`) and from Drain are drawn alike, as one `∅` chip: for the user both are "a value that changes here".
- The threshold and depth are constants of the app, not settings (Open Question 9).

**Order and determinism.** Drain's result depends on the order lines come in. In a Static Log Space, Parent Lines are fed **file by file in the Log Space's file order, each file in its own line order**, whatever the Row Order, so the same files always give the same patterns. A Live Log Space feeds lines in the order received; its templates may grow more general as lines come (Loki behaves the same).

**What the key is not:** LEVEL, MODULE and Source File are not part of it (decided 2026-12-19, Open Question 2). The row shows the **highest LEVEL** among its lines, and its tooltip lists the MODULEs and Source Files it comes from with their counts (at most 5, "+n more"). See Open Question 2.

**Lines that are not Parent Lines.**
- **Continuation Lines** are never a pattern of their own and are not counted: a stack trace is part of its Parent Line's message (rule 19). Hiding or focusing a pattern takes its Continuation Lines with it, as the Scope and Filter do.
- **Lines before the first timestamp** (no Parent Line) are grouped like the others but cannot be hidden: they are always in the Scope (rule 19). Their row says so instead of offering Hide.
- **A Chunked Record** is the whole record text the Reader Plugin gives (ADR-0037), on its first Chunk's line.
- **An empty message** is one pattern "(empty message)".

The message is masked and tokenized **whole**, however long; nothing is cut to go faster (user, 2026-12-13). A very long message makes a long token list, compared only with templates of exactly that length.

*Alternatives:* Compare's normalizer alone (measured: one request repeated with 50 user names made 50 rows; words like `bob`/`alice` are never grouped); masking alone with more fixed rules (every new kind of value would need a new rule, and the app cannot know which values matter); Drain without masking (it spends its similarity on numbers and ids, so short messages with two numbers fall under the threshold and split).

### D4. What the list shows
One row per pattern, virtualized:

| Count | Level | Pattern | First | Last | When |
|---|---|---|---|---|---|
| `3 214` · 12% | ERROR | `retry ∅/∅ after ∅ for order ∅` | 10:02:11 | 10:41:55 | ▁▂▇█▃▁ |

- **Count** over what D2 counts, with its share of those lines (one decimal under 1%, "<0.1%").
- **Level**: the highest, colored like the Level Marker.
- **Pattern**: the template, its constant tokens as written and each wildcard drawn as a muted `∅` chip (decided 2026-12-19, Open Question 4); pressing a chip opens its values (D11). Tokens are joined by one space; the spacing of the stored lines is shown when hovering (the first line as stored). It is one line, never wrapped and **never cut**: the list scrolls sideways under a fixed Count/Level, as the views do.
- **First / Last**: the time of the first and last Parent Line of the pattern in the counted rows, in the Log Space's time form; with no timestamps, the line numbers.
- **When**: a sparkline of 32 buckets over the time span of the counted rows (Static: first to last line; Live: the Live Window's span, which moves). Bars are scaled per row (each pattern's own maximum), so its rhythm shows whatever its count; the tooltip says the bucket's time and count. Without timestamps the buckets are by row position.
- **Sort** by clicking a header: Count (default, most first), Level (highest first, then count), First (newest first, for "what started late"), Last (newest first, for "what is still happening"). Kept for the run of the app.
- **Find in patterns**: a field at the top that narrows the list by text (contains, case-folded like Search, over the pattern's text with blanks), so a list of thousands is usable. It never narrows the Main View or the Focus.
- A header line: "1 284 patterns in 4 210 577 lines" (and "counting… 38%" while the Scan runs).

### D5. Actions from a pattern
- **Select a row** (click, ↑↓): the Main View's current line goes to the **first** line of the pattern in the counted rows; the Inspector follows. Like every jump, nothing is narrowed (rule 41).
- **N / ⇧N** (and ⏎ / ⇧⏎) while the list has the keyboard: next / previous line of the selected pattern after / before the current line, wrapping with a note in the status bar. "3 of 3 214" shows beside the selected row.
- **Right-click menu** on a row:
  - **Hide pattern** → a pattern condition **Hide** in the **Scope**: its lines (and their Continuation Lines) are dropped at once and no longer kept as they are read (ADR-0040). Toast "Dropped from the Main View: retry ∅/∅ after ∅…", ⌘Z restores the condition; `Show again` removes it. Either way lines come back only where they can be read again (files, Remote Files); a one-way stream keeps only new lines from then on, as the Scope section's hint says.
  - **Focus on pattern** → a pattern condition **Show** in the **Filter**: the Focus lists only its lines (opens the Bottom View's Focus Tab if no Focus Tab is in sight, as a first Filter condition does). `Stop focusing` when set.
  - **Go to first**, **Go to last**.
  - **Show values** (D11).
  - **Copy pattern** (the template with `∅`), **Copy first line** (as stored).
- The verbs match the Scope's (D4 of `main-view-scope`): **Hide** writes the Scope, **Focus on** writes the Filter.
- No "Search for this pattern": a Search Expression cannot say "any value here" without regex, and a generated regex would be a surprise in the Search field *(inferred)*.

### D6. Pattern conditions in the Scope and the Filter
- A **pattern condition** is a template (tokens, some of them wildcards) and a Value State: **Hide** or **Show** (ADR-0024: a row passes when it meets one shown pattern, or none is shown, and no hidden one). Pattern conditions combine with the other columns' conditions by AND, as one more column would (rule 13).
- They appear in the Scope and Filter sections as one card, **Patterns**, listing each condition's text (one line, sideways scroll in the card's tooltip) with its state; a condition can be removed there. Patterns are not typed by hand: they come from the Patterns group.
- A pattern is **not a Filterable Column**: it may have far more than 1000 values, and its values are not listed as checkboxes. Only the patterns the user acted on are in the card.
- **A condition matches lines, not a cluster.** A line meets a pattern condition when its masked message has the same token count and every constant token of the condition is equal at its position (a wildcard takes any token), as Loki's pattern match does. So a condition means the same thing whatever Drain does later: a template that grows more general, another order of lines, a restart, another version of the threshold. Fast path: a cluster whose template is equal to or more specific than the condition is taken whole from its `RowSet`; only a cluster more general than the condition (it grew after the condition was made) has its lines checked one by one, in the background.
- **Applied where each layer applies.** A Scope pattern condition is tested **when a line is read**, like every Scope condition (ADR-0040): the line is masked (D3, about 0.8 M lines/s per thread) and matched against the template; Drain is not needed. This runs only while the Scope holds a pattern condition. A Filter pattern condition is tested over kept lines, with the cluster fast path below.
- **Persistence:** the Scope and the Filter both keep their pattern conditions across restarts with the rest of them (ADR-0040). A condition is kept as its template, so it still applies after the file grows or the app restarts; a condition no line meets yet stays and matches nothing. Saved Scopes (per Log Format) can carry pattern conditions: noise like a heartbeat is the same in every log of that format.
- **Scope chip:** a hidden pattern counts as one hidden condition ("Scope · 3 hidden").

### D7. How it is counted (performance)
- **Lazy.** Drain runs only once the Patterns group is first shown in a Log Space, or a Filter pattern condition needs its clusters (a Filter restored with one). Scope pattern conditions need masking only, at read time (D6). Then a **Scan** (`index::scan`) reads the Parent Lines' messages again in parallel blocks, masks and tokenizes them in parallel, and one consumer feeds them to the Drain tree **in file order** (D3; not nearest-first, which would change the result). Each line gets its cluster id. Indexing is not slowed for users who never open Patterns *(inferred: the alternative of normalizing during Indexing costs every open)*.
- **Model per Log Space:** the Drain tree, and per pattern (cluster): its template tokens, a `RowSet` of its Parent Lines' rows, the highest level, the first line, and module/file tallies capped at 6 entries. Templates are the only text kept (at most 10 000 of them, each as long as its message); **no line's text is kept** (rule 43).
- **Throughput** (measured, task 2.3, one thread, release build): masking about 0.79 M lines/s per thread, run in the Scan's parallel blocks; one Drain consumer 2.2 M lines/s on the desktop app's log (≈ 940 templates) and 4.1 M lines/s on `big-5m.log`. One tree in file order keeps up with masking on 3 threads or more: about 1.2 s of Drain for the 5 M lines (734 MB) of `big-5m.log`.
- **Counting over the Scope or the Focus** is `|pattern_rows ∧ counted_rows|` per pattern, Roaring AND with cardinality only — no text read. First/Last are the first and last row of the intersection; the sparkline walks the intersection's rows and reads their time from the Line Index. Done on a worker, at most 4 times a second, after a 100 ms pause after a Scope/Filter/Search change (as ADR-0014's pause).
- **Next / previous** use `RowSet` rank/select on the intersection: O(log n).
- **Hide** drops the kept lines of the matching clusters at once (their `RowSet`s, no Scan), then the read path keeps them out. **Focus on** ANDs the Filter's row set with the union of the matching `RowSet`s. A restored Filter condition whose clusters are not built yet is matched line by line in the background meanwhile, as the Filter does for MESSAGE texts.
- **Cap:** at most **10 000 patterns** per Log Space *(inferred number)*. Lines of a pattern not seen before the cap go to one row **"Other messages"** (not hideable), and the header says "Stopped at 10 000 patterns: this log has too many distinct messages". The cap bounds the table and the list; the per-row cost stays ~2–4 bytes per Parent Line in Roaring sets.
- **Rows renumbered** (Row Order switch, a rebuild): the per-pattern sets are rebuilt from a per-line cluster id kept beside the Line Index for each file (u32 per Parent Line while Patterns is in use, dropped with the Warm Tab), without reading text. *(inferred: to be checked against how `filter_index` maps file lines to view rows, task 2.4.)*
- **Index Cache:** cluster ids and templates are not written to the Index Cache in this change (Open Question 5).
- **Memory budget:** the per-line ids and sets count in the tab's memory like the Filter's sets, and go when the tab goes Dormant.

### D8. Live Log Spaces
- Lines of a Live batch are masked and tokenized on the worker that reads the batch (ADR-0014) and fed to the Drain tree in the order received (Drain is online by design), only while the Log Space's patterns are being kept (D7 lazy). New patterns are added and templates may grow more general; counts, Last and the sparkline update with the next refresh (≤ 4/s). The list keeps its selection and scroll; a row moving because of the sort does not move the selected row out of sight *(inferred)*: while the pointer is over the list, the order holds and a "Re-sort" chip shows.
- Lines leaving the Live Window are removed from their pattern's set; a pattern with no line left is removed from the list unless a condition names it. First moves forward.
- **Pause** stops the list as it stops the Bottom View.
- After a **Break**, nothing special: the sparkline shows the gap.

### D9. "New since…"
- Yes, in this change, as the simplest form: a **New since** field in the Patterns header takes a time in any form Go to Time reads (`10:05`, `-15m`, a full date). Patterns whose **first** line in the counted rows is at or after it get a **New** badge; **Only new** narrows the list to them.
- One-press choices in its menu: **Since this tab was opened** (Live Log Space; the moment the tab started reading), **Since the last Break**, **Since the current line**.
- Not kept across restarts *(inferred)*.
- *Why:* "what started after the deploy" is the second question after "what is noisy"; the first-seen time is already known per pattern, so it costs a comparison. *Alternatives:* compare against a Run (rejected: Compare does that); highlight new patterns in the Main View (rejected: a new paint layer; the user can Focus on the pattern).

### D10. Compare is not changed
Patterns groups on purpose and shows what it grouped (the `∅` chips, D11, Focus on pattern); Compare must show every difference. Measured option B and Drain are therefore Patterns-only: Compare keeps `compare::normalize` and its matching exactly as ADR-0036 says, and its spec does not change in this change. The user also questioned Compare's own fixed list (2026-12-19): diff tools ignore nothing unless the user turns on a visible option (`git diff -w`, `-I <regex>`, WinMerge line filters). That is a separate change for Compare: pair similar lines, highlight every changed word, count every change as a difference, and ignore values only through visible switches.

### D11. Values behind a wildcard
- Pressing a `∅` chip, or **Show values** in the row's menu, opens a small list under the row: for each wildcard of the template, its most frequent values with their counts and share (at most 10, then "+n more values"), like Datadog's Pattern Inspector. Values are what the wildcard covers in the line's masked or unmasked text: for a masked `∅` the original value (`214ms`), for a Drain wildcard the token (`bob`).
- They are read on demand, in the background, from the pattern's lines in the counted rows (D2): up to 100 000 lines, then "from the first 100 000 of 3 214 000 lines" *(inferred limit)*. Nothing is kept once the list closes.
- A value's right-click menu has **Focus on this value** (a Filter condition: the pattern with that wildcard fixed to the value, as a pattern condition of the same template with the token constant) and **Copy value**.
- *Why:* grouping hides which values were grouped (`connection closed by peer` and `connection reset by peer` become `connection ∅ by peer`); the values list shows them at once (`closed · 12`, `reset · 3`), so grouping hard is safe.

## Risks / Trade-offs

- [Drain merges messages that differ by a word with meaning (`connection closed by peer` / `connection reset by peer`, `status=ok` / `status=failed`)] → the values list (D11) shows them with counts; Focus on this value splits them; the Level column shows the highest level.
- [Templates change as lines come (Live), so a row's text can become more general while the user reads it] → the row keeps its place and id; pattern conditions match lines, not clusters (D6), so they never change meaning.
- [Messages of different token counts never group (`args: a b` / `args: a b c`)] → accepted, as in Drain; masking already folds the common cases (paths, `name=` values).
- [The constants were chosen on a few logs (macOS, the desktop app, synthetic)] → they are one place in the code; re-check on users' logs once Patterns exists, with the same over-general count as the alarm.
- [A hidden pattern drops an ERROR the user needs; on a one-way stream it is gone for good] → the Level column shows the highest level before hiding; the hidden section lists the condition; Undo restores the condition (and the lines that can be read again); the Scope chip and the Scope section's hint (ADR-0040).
- [First Scan on a multi-GB file takes seconds] → progressive in file order (counts grow, "counting… 38%"), cancellable when the tab is left (as any Scan); a Live Log Space only scans its Live Window.
- [Memory on 100M-line files] → ~2–4 bytes per Parent Line plus u32 ids while in use; dropped with the Warm Tab; Open Question 5 for persistence.
- [Depends on the Scope's code] → ADR-0040 is accepted; task 1.1 checks how far `main-view-scope` is built and orders the work.

## Migration Plan

- No stored state changes until a pattern condition is written; an older app reading a Scope with a pattern condition ignores that condition (the Scope's store skips unknown kinds) *(to confirm against the Scope's serde, task 1.1)*.
- `bottom_view.tsv` gets one more group id. A file written before Patterns existed puts Patterns in the first column after Bookmarks; an older app reading a new file drops the unknown group *(to confirm, task 4.1)*, the others keep their places.
- Rollback: remove the group; pattern conditions are skipped.

## Open Questions

All settled on 2026-12-19 (the user took the proposed defaults); none is open.

1. ~~Blank more than Compare does?~~ Mask with Compare's normalizer plus `name=` values and URLs/paths (Patterns only), then Drain (D3). Compare unchanged (D10).
2. ~~LEVEL (or MODULE) in the key?~~ No. The row shows the highest level and, in its tooltip, the modules and files.
3. ~~Default counted lines?~~ The Main View (the Scope). The Main View | Focus switch is kept per Log Space for the run of the app, not across restarts.
4. ~~First value instead of `∅`?~~ `∅`; the values list (D11) opens what is behind it.
5. ~~Pattern ids in the Index Cache?~~ Not in this change; later, if the first Scan of a large file proves slow in use.
6. ~~MCP `list_patterns`?~~ Not in this change; a follow-up (ADR-0025 lets agents do what the user can).
7. ~~Overview Ruler lane for the selected pattern?~~ No; the sparkline and N / ⇧N cover it, and the ruler keeps its four lanes.
8. ~~Keys never blanked?~~ Dropped: the app cannot know which keys matter; the values list (D11) shows them.
9. ~~How hard to group as a user choice?~~ One fixed set of constants in this change; a "Grouping: strict · normal · loose" switch only if users ask.
10. ~~One Drain tree or one per block?~~ One tree: measured fast enough (2–4 M lines/s).
