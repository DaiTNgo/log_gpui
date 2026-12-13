# 17: Layout shift in the Main View

**What to build:** The Column Header and the rows stay put while a Live Log Space grows and as strips come and go.

**Blocked by:** none

**Status:** ready-for-human

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `grid.rs:93-113`, run by the effect at `lib.rs:145-150` on each `file` change (`live/mod.rs:534`) | A new line has a longer TIMESTAMP, SOURCE, LEVEL, MODULE or field value | That column widens 7.3 pt a character: every column to its right, the header and the start of MESSAGE shift, in the Main View and the Focus Tab | Widths change only when a space opens or on the user's action, or grow in coarse steps with a reserve | likely |
| 2 | `live/ui.rs:148-191`, used as the list's header and footer in `grid.rs` | Connection lost or back, Pause, Full Read Limit, older lines leaving | A strip of 28 to 30 pt comes or goes above the rows | A fixed strip height; overlay or reserve | unsure (depends on how the list anchors) |
| 3 | `live/ui.rs:120-134` | Load more is pressed | [Load more][▾] → [Cancel] → [Load more][▾][Back to Live Window]: Load more moves about 130 pt, Cancel lands where ▾ was | A stable order, or a slot per button | sure |
| 4 | `grid.rs:616-618`, `focus_pane.rs:1034` | Content becomes wider than the view | The room for the horizontal bar goes 0 ↔ 12 pt: at the end of the list the last rows move 12 pt | Always leave the 12 pt | likely, low |
| 5 | `grid.rs:261` | A line is selected | The gutter's border is 2 pt on the current line, 1 pt elsewhere: the number may sit 1 pt left | Always 2 pt, the second in the ground color | unsure |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

## Comments

2026-12-13, agent: Row 3 fixed (b715771). Open, need the app: 1, 2, 4, 5.
