# 0040. The Scope Decides Which Lines Are Kept; Filter And Search Narrow Only The Focus

_Accepted 2026-12-19 (change `main-view-scope`). Partly supersedes ADR-0008 ("the view always shows every line"), ADR-0021 (the Parsed View "always shows every line"), ADR-0005 ("no presets", "no quick menu on values") and ADR-0030 ("the Filter is not kept across restarts"). Replaces the ADR the `quick-hide-and-saved-filters` change planned (numbered 0036 there)._

## Context

ADR-0008 made the Main View show every line of the files and moved Filter and Search to the Focus Pane (now the Bottom View), so that narrowed lines could be read next to their context, as in klogg. That holds for one situation at a time. It does not hold for noise: in a Logcat or a multi-service log most lines belong to apps, modules or sources the user never reads. They bury the overview the Main View is there for, and they fill the Live Window, the Remote Cache and memory.

On 2026-12-19 the user set the model: the Main View is the overview of **what I care about**; the Focus is for **one situation**, switched on and off, with the Main View there to look back at; and **a line outside what I care about is not kept at all**.

## Decision

**The Scope is applied when a line is read.** Each Log Space and File View has a Scope: values of Filterable Columns shown or hidden (ADR-0024's rules), texts in MESSAGE ("contains", Show or Hide), and the Sources ticks. Every line is tested as it is read, with its Continuation Lines; a line outside the Scope is dropped and stored nowhere: not in the Line Index, the Live Window, the Remote Cache or memory. The Main View shows every kept line. An empty Scope keeps every line, as before.

**Widening reads again what can be read again.** Local files, Local Live Files, archives and Remote Files are read again when the Scope widens; one-way streams (Logcat, Remote Command, Terminal Log Space, Browser Console) only keep new lines from then on. Narrowing drops held lines at once, with no confirmation; Undo restores the condition but not lines of one-way streams. Instead of asking, the Scope section and the Filter section each carry their own always-visible hint saying what they do.

**The Filter and Search narrow only the Focus, over kept lines.** They never narrow the Main View. The Filter's value lists come from kept lines.

**Both are kept per Log Space across restarts.** Each Log Space (and File View) keeps its Scope and its Filter with the Time Range. This reverses ADR-0030's "the Filter is not kept": its worry, lines missing after a restart, came from a Filter that hid lines from the view; a Filter that only narrows the Focus hides nothing from the overview. Search is not kept: Search History, shared by the whole app, brings it back.

**Always visible.** While the Scope has conditions, a chip on the Main View says so and how many lines it dropped; Show all lines turns it off from then on. Saved Scopes are kept per Log Format, and a default one applies to new Log Spaces of that format from their first line.

**One verb per layer from a cell.** `Hide …` writes the Scope; `Focus on …` writes the Filter.

**Line numbers.** File-backed rows keep the file's own line numbers, with gaps where lines were dropped; one-way streams are numbered over kept lines.

## Considered Options

- **Keep the Main View showing every line (ADR-0008 as is)**: rejected by the user; noise drowns the overview.
- **A Scope that only hides lines from the Main View and keeps them**: rejected by the user; noise should cost nothing, and "hidden but still there" makes counts and memory hard to reason about.
- **Keep a hidden copy of dropped lines for Undo**: rejected; it is keeping them.
- **Ask before dropping lines that cannot be read again**: rejected by the user; a hint in the Scope section is enough.
- **A "pin to Main View" switch on Filter conditions**: rejected; one condition with two meanings.
- **Keep Sources ticks apart from the Scope**: rejected; two ways to decide what is kept.
- **Keep the Filter empty after a restart (ADR-0030)**: reversed by the user.
- **Saved Filters for the Focus in this change**: left to another change.

## Consequences

- Lines dropped from a one-way stream cannot be recovered; the Scope's hint says so beforehand, and the toast and the chip's dropped count after.
- An unticked source is no longer kept (it was "still read"); a Remote File comes back by re-reading.
- Counts change meaning: Matches, errors, the ruler, Bookmarks, Compare and the MCP tools see only kept lines.
- A Bookmark line dropped by a narrowing shows "no longer held", as a line out of the Live Window does.
- The Live Window and the Remote Cache hold more useful lines for the same size.
- A Log Space reopened after a restart lists its last Filter in the Focus.
- `quick-hide-and-saved-filters` shrinks to its Search History completion.
- ADR-0012 ("Search matches the whole view") stands, with "the whole view" being the kept lines.
- Rule 21 ("No Quick Filter Menu") of CONTEXT.md is dropped; ADR-0005's other reasons (no regex, no field operators, the section as the only place conditions show) stand.
