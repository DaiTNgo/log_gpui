# 15: Layout shift in the view bar on a tab switch

**What to build:** Search and Go to time stay where they are when the user moves between a Static and a Live tab.

**Blocked by:** none

**Status:** resolved

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `view_bar.rs:358`, holder at `live/ui.rs:23-42` | A switch between a Static and a Live tab | Pause and Clear exist only on a Live tab: Search loses 60 pt, its ↑ ↓ and history buttons and the whole Go to time field jump 60 pt | Reserve the 60 pt always (buttons not shown on a Static tab), or move the two buttons to a place with reserved room | sure |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

## Comments

2026-12-13, agent: Row 1 fixed (b715771): Pause/Clear holder always takes its room; test in tests/live.rs.
