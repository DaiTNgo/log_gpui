# 0042. Patterns Group Lines By Compare's Normalized Message, And Hide Or Focus Through The Scope And The Filter

_Status: proposed (draft, 2026-12-19). Change `line-patterns`, spec `line-patterns`. Builds on ADR-0036 (Compare's normalizer), ADR-0034 (Bottom View groups) and ADR-0040 (Scope and Filter, change `main-view-scope`, not merged yet). It supersedes nothing._

## Context

Most lines of a large log are a few hundred messages repeated with other values. The user finds noise by scrolling and finds the unusual by guessing a Search. Grafana's dedup, Loki and Datadog Patterns and Chrome's "group similar" show one list instead: this message, so many times, first and last seen. On 2026-12-19 the user agreed to add such a list. Three things had to be decided together, because each constrains the others: what makes two lines "the same message", where the list lives, and where an action on it ("hide this", "only this") is written.

## Decision

**The key is Compare's normalized message.** A pattern is the MESSAGE of a Parent Line with the values Compare blanks (UUIDs, hex of eight characters or more, numbers with their unit, dates and times) replaced by `∅`. The normalizer moves out of `compare.rs` and is shared; Compare does not change. LEVEL, MODULE and Source File are not in the key; Continuation Lines belong to their Parent Line and are not counted. The message is normalized whole, never cut.

**Patterns is a group of the Bottom View**, one tab, in every Log Space, placed like any group. It counts the Main View's rows (the Scope) by default, or the Focus (Scope ∩ Filter ∩ Search) with a switch. Selecting a pattern moves the current line; N / ⇧N step through its lines; nothing is narrowed by a jump.

**Actions write the existing layers, not a new one.** Hide pattern writes a pattern condition Hide into the **Scope** (the lines leave the Main View; kept across restarts with the Scope). Focus on pattern writes a pattern condition Show into the **Filter** (the Focus lists only it; dropped on restart with the Filter). A pattern condition is a new kind of condition beside the column ones, held by its normalized text, with ADR-0024's Show/Hide rule, and is not a Filterable Column (no 1000-value limit, no checkbox list).

**It is counted lazily, in the background, without holding text.** Nothing is computed until the group is first shown, or a pattern condition must be applied; then a Scan normalizes the Parent Lines' messages and builds one row set per pattern. Counting over the Scope or the Focus, Hide and Focus on are row-set operations with no text read. Live batches are normalized on their worker (ADR-0014). At most 10 000 patterns per Log Space; the rest go to one "Other messages" row, and the list says so.

## Considered Options

- **A clustering algorithm (Drain, token similarity) as the key**: rejected for now. It finds more, but its groups shift as lines arrive and cannot be explained in one sentence; Compare's fixed, tested list can. Revisit with measurements (design Open Question 1).
- **Key by (LEVEL, message) or (Source File, message)** as Compare does: rejected for now; the user asked about "this error", a message. The row shows the highest LEVEL and the modules and files it comes from.
- **Patterns in a Side Panel, or as a "group similar" mode of a Focus Tab**: rejected. The dock holds settings of the view, not lists of lines; grouping inside a Focus Tab would change its Gutter, Focus Find and Line Selection into special cases.
- **Hide pattern writing the Filter** (as Grafana hides within a query): rejected. On 2026-12-19 the user said noise must leave the overview; that is the Scope's job (ADR-0040).
- **Normalize during Indexing**: rejected. Every open would pay for a list most opens never show.
- **A pattern as a column with values (Filterable Column)**: rejected. Pattern counts are in the thousands, far past the 1000 values a Filterable Column may have, and a checkbox list of them is unusable.

## Consequences

- One definition of "the same line" for Compare and Patterns. Changing the normalizer changes both, and pattern conditions saved by text may stop matching; the normalizer carries a version.
- The Scope and the Filter learn a second kind of condition. Their sections gain a Patterns card; Saved Scopes may carry pattern conditions.
- Messages whose variable parts are words (user names, paths, `key=value`) make many patterns; the cap bounds the cost and the list says when it is reached.
- The first open of Patterns on a multi-GB file costs a Scan of seconds; it is progressive and cancellable. Pattern ids are not in the Index Cache yet.
- Patterns depends on `main-view-scope`: without the Scope there is no Hide pattern.
