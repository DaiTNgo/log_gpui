## Why

A large log is mostly the same few hundred messages said again and again with other values (`retry 3/5 after 214ms`, `GET /api/cart/52 200`). Today the user finds noise by scrolling and finds "what is unusual" by guessing a Search. Grafana's dedup, Loki and Datadog Patterns and Chrome DevTools' "group similar" answer this with one list: **this message, 3 214 times, first at 10:02:11, last at 10:41:55**. On 2026-12-19 the user agreed to add it. Compare (ADR-0036) already blanks UUIDs, long hex, numbers with their unit and times to match lines, so the key exists and is tested. The Scope (change `main-view-scope`, branch `claude/fervent-wu-977226`, ADR-0040) gives the place where noise goes: hiding a pattern narrows the Main View; focusing on one narrows the Focus.

## What Changes

- **Patterns group** (new) in the Bottom View, one tab, beside Focus Tabs, Bookmarks, Terminal, Inspector and OpenTelemetry: always there, in every Log Space (Static and Live), placed and moved like any group (ADR-0034).
- A **Pattern** is the MESSAGE of a Parent Line with the values Compare blanks (UUIDs, hex ≥ 8, numbers with their unit, dates and times, and now also the value after `name=` and URLs/paths) replaced by a blank. Continuation Lines belong to their Parent Line's pattern and are not counted. LEVEL, MODULE and Source File are not part of the key.
- Each row of the list: **count** (with its share), the **highest LEVEL** seen, the **pattern** (whole, blanks drawn as a muted `∅` chip; never cut), **first** and **last** time, and a **sparkline** of when it happens over the view's time span. Sorted by count (default), first, last or level; a find field narrows the list.
- **Counted over** the Main View's rows (the Scope) by default; a switch counts over the Focus instead (Scope ∩ Filter ∩ Search), for "the patterns of these errors".
- **Actions** from a pattern: select → the view goes to its first line; **N / ⇧N** go to its next / previous line; **Hide pattern** (Scope condition, the lines leave the Main View, with their Continuation Lines); **Focus on pattern** (Filter condition, the Focus lists only it); Go to last, Copy pattern. Each change is one Undo step.
- **New since…**: a time (any form Go to Time reads) after which patterns whose first line is later are marked **New**, with "Only new". In a Live Log Space, "since this tab was opened" is one press.
- **Pattern conditions** (new kind) in the Scope and in the Filter: a list of patterns hidden or shown, beside the column conditions; the Scope keeps them across restarts as it keeps the rest of itself; the Filter drops them on restart as it drops the rest of itself.
- **Counting is a background Scan**, started the first time the Patterns group is shown in a Log Space, progressive, off the UI thread; then kept up to date as Live lines arrive and leave the Live Window. At most **10 000 patterns** per Log Space; past that, new ones are counted in one "Other messages" row and the list says the log has too many distinct messages.
- `log_core::compare::normalize` moves to a shared module used by Compare and Patterns, and gains two rules for both: the value after `name=` and URLs/paths of two segments or more (chosen 2026-12-19 from `measurements.md`). **BREAKING (Compare):** two lines that differ only by such a value now match, with the value painted yellow, instead of showing as a difference.

## Capabilities

### New Capabilities
- `line-patterns`: the Patterns group, what a pattern is (key, Continuation Lines, cap), the list (columns, sparkline, sort, find), what it counts over, jumping, Hide and Focus on through pattern conditions in the Scope and the Filter, New since…, Live updates and background counting.

### Modified Capabilities
- `log-compare`: "the same line" also ignores `name=` values and URLs/paths.
- `bottom-view-layout`: the groups of a column now include Patterns, and "Reset Panel Layout" places it after Bookmarks.

## Impact

- **Depends on `main-view-scope`** (not in main yet): Hide pattern writes the Scope. If Patterns lands first, Hide pattern is left out until the Scope exists (tasks 1.1).
- `log_core`: new `pattern` module (normalizer moved from `compare.rs`, pattern table, per-pattern `RowSet`s, counts, first/last, sparkline buckets), a Scan consumer on `index::scan`, pattern conditions evaluated beside `filter::FilterState` and the Scope.
- `log_nsh`: a Patterns group in the Bottom View (`bottom_view` layout, `bottom_view.tsv` group id), its list view, the Scope and Filter sections (a Patterns card), navigation (`view_nav.rs`), Live batch path (`live/`), Command Palette commands.
- Docs: `CONTEXT.md` (Pattern, Patterns group, Pattern condition, New since; Bottom View, Scope, Filter reworded), ADR-0042 (draft, `docs/adr/0042-…`).
- No new dependency. Memory: about 2–4 bytes per Parent Line for the per-pattern row sets, plus per pattern a small record (no message text is kept).
