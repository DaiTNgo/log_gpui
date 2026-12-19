# 0036. Compare Two Runs Split By A Start Keyword, Matched Like Git Diff

_Adds Compare, a tab that sets two Runs of a log side by side (spec `log-compare`, change `compare-runs`). It changes nothing that exists._

## Context

When a run fails, the first question is "where does it differ from the run that worked". The app had no way to put two runs next to each other: the user opened two tabs and read back and forth, hunting for the difference. A Follow ID would tell which lines belong to one request in a log written by several at once, but it was set aside (2026-12), so the app cannot cut a log by request. On 2026-12-13 the user chose a Compare that reads like git diff, kept small, and a way to pick the runs with one start keyword the user types.

## Decision

**A Run is cut by a Start Keyword.** A line that matches the Start Keyword starts a Run; the Run ends just before the next matching line, or at the last line of the Log Space. A line before the first match belongs to no Run. The keyword is matched like Search (case-insensitive, over the whole raw line, a regex when the Regex Switch is on), so there is nothing new to learn and the same matching code runs. There is no end keyword.

**Two Runs side by side, matched in order like git diff.** Each side is the lines of its Run that pass the Filter of its Log Space, at most 10,000. Two lines are "the same line" when they have the same Source File and the same message after UUIDs, hex of eight characters or more, numbers (with their unit) and times are replaced by a blank. The two sides are matched in order by a Myers diff on that key. The time of a line never takes part in matching; it is shown as Δt from the start line of its Run.

**What counts as a difference.** A block of lines on one side only, or a matched pair whose LEVEL differs (LEVEL is not in the key, so INFO on one side and ERROR on the other still match and are reported). A value that differs (`cart=52` against `cart=31`) is painted yellow and is never a difference, since nearly every line has a number that differs. The top line says "Differs from +Δt", the Δt of the first line of the first difference, with one short sentence.

**Compare is a third kind of tab**, beside a Log Space's tab and a File View. It has no row on the sidebar: it is a way to look at logs, not a log. It is kept across restarts, closes when a Log Space it uses is removed, and comes back when the removal is undone.

**A Live side is a snapshot.** Two sides that rearrange themselves while the user reads cannot be followed. "New lines · Update" recomputes and keeps the selected difference if it is still there.

## Considered Options

- **Match by Δt**: rejected. It breaks when the two runs go at different speeds, and the user dropped the control that chose how to align.
- **A start and an end keyword**: rejected. It asks for two inputs where one is enough for sequential logs (app start, a job, a test case, a boot), and an end that never comes leaves a Run with no bounds.
- **Cut a Run by request, with a Follow ID**: out of scope until Follow ID exists. Compare does not tell the lines of two requests apart in a log written by several at once; the picker says so.
- **Count a changed value as a difference**: rejected. N would stop on almost every line.
- **Let the user add normalizing patterns** (an order code made of letters, say): not now; wait for feedback.

## Consequences

- The core is pure (`log_core::compare`: cutting Runs, normalizing, matching, finding differences) and tested without a UI. The tab, the picker and the view are in `log_nsh`.
- Normalizing can make two different lines look the same. The list of replacements is fixed and tested, and only the value is painted yellow, so nothing that differs is hidden.
- Each side is cut at 10,000 lines after Filter and says so, because Myers costs O((N+M)·D).
- "Run" now also means a stretch of a log (see CONTEXT.md); the Run of a Remote Command is one such stretch, found by its Generation instead of a keyword.
