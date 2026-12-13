# 19: Layout shift in the Inspector and the Focus Pane's Find

**What to build:** Moving the current line does not move the Inspector's text, and the Find arrows stay under the pointer.

**Blocked by:** none

**Status:** resolved

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `inspector.rs:287-304`, rows left out in `time_delta.rs:219-253` | The current line changes: no timestamp (0 rows), first line (no "previous"), no module, merged or not | The time band has 0 to 4 rows: all text below moves 18 pt a row, 29 pt more between none and some | The same rows always, "—" where nothing is measured | sure |
| 2 | `time_delta.rs:223` | About 120 ms after a line is chosen the look-back answers "absent" | The "…" row is removed: the text below jumps 18 pt | Keep the row with "—" | sure |
| 3 | `focus_pane.rs:987-989` | ↓ or ↑ is pressed ("41 finds" → "1 of 41" → "10 of 41"), typing, new live lines | The count sits before the arrows with no width: both arrows move under the pointer | Arrows before the count, or a min width | sure |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

## Comments

2026-12-13, agent: Rows 1–3 fixed (9106c29); new Mark::Nothing shows "—".
