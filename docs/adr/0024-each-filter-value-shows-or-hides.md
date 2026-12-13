# 0024. Each Filter Value Shows Or Hides On Its Own

## Context

A Filter column had one Hide Mode (ADR-0005): every value of the column either showed only its rows or hid them. A user who wanted, in one column, to show a few values and hide others could not, for example to show the paths containing `/api/` but hide `/api/health`.

## Decision

**A Value State per value.** Each Filter Value and Custom Value of a column is off, Show or Hide. Its checkbox steps Off → Show → Hide → Off: empty, an accent tick, a grey cross with the value's text muted. A Custom Value is added as Show; after Hide a press removes it. The column-wide Show only | Hide switch is gone.

**How a column passes.** A row passes a column when it meets one of its shown values, or the column shows none, and meets none of its hidden values. Columns and the Time Range still combine with AND. A row with no value in the column is hidden while the column shows values and kept while it only hides (CONTEXT rule 18).

**Old Filters load.** A column saved with `hide: true` loads with each of its values hidden, so it filters as before; it is saved again in the new form (`hidden`, `hidden_custom`).

## Consequences

- With exact values, mixing is mostly redundant: showing `7` already hides every other value. Mixing pays with Custom Values, or to hide a few values while showing a contains.
- The Hide state of a checkbox is found by pressing it again; there is no second control for it.
- Highlight Rules are unchanged: a rule still paints the rows that meet its condition.
