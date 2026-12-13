# 18: Layout shift in the right dock

**What to build:** Filter and Highlights keep their rows in place when a hint, an error or a × shows, and while a Live Log Space grows.

**Blocked by:** none

**Status:** ready-for-human

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `right_dock.rs:334-336` | The first value is ticked, the first character of a Time Range, Clear all | "No conditions — every line shows" leaves the flow: every row below jumps about 21 pt, with the checkbox being clicked | Keep the line's room, or say it in the head's summary | sure |
| 2 | `right_dock.rs:750`, `:928-930` | A bad Highlight Rule is entered; the next key clears it | An error line of 15 to 23 pt appears and goes: the rules below move | Reserve one line while the form or edit is open | sure |
| 3 | `right_dock.rs:314-331` | The first character in From or To; clearing | The × (18 pt) joins the row: "–" and the To field shift 9 to 12 pt while typing | Keep the box, × at opacity 0 when empty | sure |
| 4 | `filter_hl.rs:61`, `right_dock.rs:160`, `:543`, redone on each `file` change (`filter_hl.rs:251-268`) | New lines in a Live Log Space | Value lists and Detected rows are sorted by count again: rows swap under the pointer | Keep the order a list had when opened, add new values at the end | likely |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

## Comments

2026-12-13, agent: Rows 1–3 fixed (b715771). Row 4 (Live values re-sorting) open, needs the app.
