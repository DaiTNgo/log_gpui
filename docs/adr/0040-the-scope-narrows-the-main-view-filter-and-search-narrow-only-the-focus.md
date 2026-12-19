# 0040. The Scope Narrows The Main View; Filter And Search Narrow Only The Focus

_Draft (change `main-view-scope`). Partly supersedes ADR-0008 ("the view always shows every line"), ADR-0021 (the Parsed View "always shows every line") and ADR-0005 ("no presets", "no quick menu on values"). Replaces the ADR the `quick-hide-and-saved-filters` change planned (numbered 0036 there)._

## Context

ADR-0008 made the Main View show every line of the files and moved Filter and Search to the Focus Pane (now the Bottom View), so that narrowed lines could be read next to their context, as in klogg. That holds for one situation at a time. It does not hold for noise: in a Logcat or a multi-service log most lines belong to apps, modules or sources the user never reads, and the overview the Main View is there for is buried under them. Only unticking a source in Sources came close, and `quick-hide-and-saved-filters` was about to make "Hide `chatty`" narrow only the Bottom View.

On 2026-12-19 the user stated what the two parts are for: the Main View is the full overview of **what I care about**, set once and rarely changed; the Focus is for **one situation**, switched on and off, with the Main View there to look back at the overview.

## Decision

**Two layers, two names, two sections.**
- The **Scope** of a view decides which lines the **Main View** shows. Rarely changed, kept across restarts, with Saved Scopes per Log Format (one may be the default for new Log Spaces). Its conditions are values of Filterable Columns shown or hidden (ADR-0024's rules), texts in MESSAGE ("contains"), and the Sources ticks. It has no Time Range.
- The **Filter** and **Search** decide which lines **of the Scope** the **Focus (Bottom View)** lists. They never narrow the Main View. The Filter is still not kept across restarts.
- "The Main View shows every line" now means every line **in the Scope**. An empty Scope is exactly the old Main View.

**Always visible, always reversible.** While the Scope hides anything, a chip on the Main View says so ("Scope · 3 hidden · 12% of lines"); **Show all lines** pauses it and draws the hidden lines muted. Every change is one Undo step.

**One verb per layer from a cell.** The Line Menu offers `Hide …` (Scope) and `Focus on …` (Filter, Show); on text selected in MESSAGE, `Hide lines containing …` and `Focus on lines containing …`. These are shortcuts: the conditions live and show only in their sections.

**Everything that counts lines counts the Scope.** Search Matches, the status bar's errors and warnings, the Overview Ruler and its Lens, navigation, Compare and the MCP tools work on the lines in the Scope (with the Filter on top where they did before). Lines are still read and held whatever the Scope; Copy as one file writes them all.

## Considered Options

- **Keep the Main View showing every line (ADR-0008 as is)**: rejected by the user; noise drowns the overview.
- **A "pin to Main View" switch on Filter conditions**: rejected; one condition with two meanings, and the user asked for two clearly separate ideas.
- **Let the Filter narrow both views (before ADR-0008)**: rejected; loses reading a situation next to its context, the reason for the Focus.
- **Keep Sources ticks apart from the Scope**: rejected; two ways to hide lines from the Main View would need two indicators and two pauses.
- **Saved Filters for the Focus as well**: deferred; the Focus is situational.

## Consequences

- Counts change meaning: a Match count or an error count no longer includes lines outside the Scope; the chip makes the reason visible.
- The context sidebar has a Scope section above Filter; the two look alike and are told apart by their headers and verbs.
- `quick-hide-and-saved-filters` shrinks to its Search History completion.
- ADR-0012 ("Search matches the whole view") stands, with "the whole view" being the Scope.
- Rule 21 ("No Quick Filter Menu") of CONTEXT.md is dropped; ADR-0005's other reasons (no regex, no field operators, the section as the only place conditions show) stand.
