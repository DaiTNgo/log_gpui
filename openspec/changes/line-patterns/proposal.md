## Why

A large log is mostly the same few hundred messages said again and again with other values (`retry 3/5 after 214ms`, `GET /api/cart/52 200`). Today the user finds noise by scrolling and finds "what is unusual" by guessing a Search. Grafana's dedup, Loki and Datadog Patterns and Chrome DevTools' "group similar" answer this with one list: **this message, 3 214 times, first at 10:02:11, last at 10:41:55**. On 2026-12-19 the user agreed to add it. Grouping must also catch values that are words (`user bob logged in` / `user alice logged in`), as Loki and Datadog do with Drain-like template mining, and must show what it grouped (Datadog's Pattern Inspector). Compare (ADR-0036) already blanks UUIDs, long hex, numbers with their unit and times; that code is reused as the first masking step. The Scope (change `main-view-scope`, branch `claude/fervent-wu-977226`, ADR-0040) gives the place where noise goes: hiding a pattern narrows the Main View; focusing on one narrows the Focus.

## What Changes

- **Patterns group** (new) in the Bottom View, one tab, beside Focus Tabs, Bookmarks, Terminal, Inspector and OpenTelemetry: always there, in every Log Space (Static and Live), placed and moved like any group (ADR-0034).
- A **Pattern** is a template mined by **Drain** from the MESSAGE of Parent Lines after **masking** (Compare's normalizer as it is, plus the value after `name=` and URLs/paths, for Patterns only). Positions that change become a wildcard `∅`. Static Log Spaces are fed in file order, so the result does not depend on the Row Order. Continuation Lines belong to their Parent Line's pattern and are not counted. LEVEL, MODULE and Source File do not decide the pattern.
- **Values behind a wildcard**: pressing a `∅` lists its most frequent values with counts (`closed · 12`, `reset · 3`), with Focus on this value, so grouping never hides what it grouped.
- Each row of the list: **count** (with its share), the **highest LEVEL** seen, the **pattern** (whole, blanks drawn as a muted `∅` chip; never cut), **first** and **last** time, and a **sparkline** of when it happens over the view's time span. Sorted by count (default), first, last or level; a find field narrows the list.
- **Counted over** the Main View's rows (the Scope) by default; a switch counts over the Focus instead (Scope ∩ Filter ∩ Search), for "the patterns of these errors".
- **Actions** from a pattern: select → the view goes to its first line; **N / ⇧N** go to its next / previous line; **Hide pattern** (Scope condition: the lines are dropped and no longer kept, with their Continuation Lines, ADR-0040); **Focus on pattern** (Filter condition, the Focus lists only it); Go to last, Copy pattern. Each change is one Undo step.
- **New since…**: a time (any form Go to Time reads) after which patterns whose first line is later are marked **New**, with "Only new". In a Live Log Space, "since this tab was opened" is one press.
- **Pattern conditions** (new kind) in the Scope and in the Filter: templates hidden or shown, matched against each line (same token count, constant tokens equal), so their meaning does not change when Drain's templates grow; both keep them across restarts with the rest of themselves (ADR-0040). A Scope pattern condition is tested when a line is read (masking + template match, no Drain).
- **Counting is a background Scan**, started the first time the Patterns group is shown in a Log Space, progressive, off the UI thread; then kept up to date as Live lines arrive and leave the Live Window. At most **10 000 patterns** per Log Space; past that, new ones are counted in one "Other messages" row and the list says the log has too many distinct messages.
- **Compare does not change.** Patterns calls `compare::normalize` as its first masking step; its extra masking and Drain are Patterns-only (Compare must show every difference; its own rules are a separate change).

## Capabilities

### New Capabilities
- `line-patterns`: the Patterns group, what a pattern is (masking, Drain, order, Continuation Lines, cap), values behind a wildcard, the list (columns, sparkline, sort, find), what it counts over, jumping, Hide and Focus on through pattern conditions in the Scope and the Filter, New since…, Live updates and background counting.

### Modified Capabilities
- `bottom-view-layout`: the groups of a column now include Patterns, and "Reset Panel Layout" places it after Bookmarks.

## Impact

- **Depends on `main-view-scope`** (ADR-0040, accepted 2026-12-19): Hide pattern writes the Scope, which drops lines when they are read. If Patterns lands before the Scope's code, Hide pattern is left out until it exists (task 1.1).
- `log_core`: new `pattern` module (masking on top of `compare::normalize`, a Drain tree, per-pattern `RowSet`s, counts, first/last, sparkline buckets, template matching for conditions, values behind a wildcard), a Scan consumer on `index::scan`, pattern conditions evaluated beside `filter::FilterState` and the Scope.
- `log_nsh`: a Patterns group in the Bottom View (`bottom_view` layout, `bottom_view.tsv` group id), its list view, the Scope and Filter sections (a Patterns card), navigation (`view_nav.rs`), Live batch path (`live/`), Command Palette commands.
- Docs: `CONTEXT.md` (Pattern, Patterns group, Pattern condition, New since; Bottom View, Scope, Filter reworded), ADR-0042 (draft, `docs/adr/0042-…`).
- No new dependency. Memory: about 2–4 bytes per Parent Line for the per-pattern row sets, plus per pattern its template and a small record (no line text is kept). Measured (task 2.3, `measurements.md`): one Drain consumer runs at 2–4 M lines/s; constants: wildcards not counted as equal, routing by the first token, threshold 0.5.
