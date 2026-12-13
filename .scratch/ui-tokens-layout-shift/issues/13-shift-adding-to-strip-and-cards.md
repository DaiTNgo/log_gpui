# 13: Layout shift from the "Adding to" strip and the Bookmark cards

**What to build:** Turning "+ Add lines" on or off, and rebuilding the Bookmarks list, leave the rows and cards where they are.

**Blocked by:** none

**Status:** ready-for-human

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `bookmarks.rs:23`, placed at `lib.rs:200`, `focus_pane.rs:1043`, `bookmarks.rs:330` | "+ Add lines" on a card, Done, Esc | A 28 pt strip joins the flow: the Column Header and every row of the Main View, the Focus Pane's Find bar and rows, and every card (with the button just pressed) move 28 pt | Lay the strip absolute over the top of each area, or keep its 28 pt always | sure |
| 2 | `bookmarks.rs:158`, `:302-307`, `:331-333` | The card list is rebuilt while the pane is under 520 pt wide (a bookmark added, a line removed, the target toggled) | Each card is built one row high, then grows 26 pt a frame later | One `wide` signal for the list, measured on the scroll view, outside `card()` | likely |
| 3 | `bookmarks.rs:204-209` | The target is toggled | "+ Add lines" ↔ "Adding here": the button's left edge and the text beside it move about 10 pt | Fixed width | sure, low |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

## Comments

2026-12-13, agent: Rows 1, 3 fixed (9106c29). Row 1: the strip now lies over the Column Header / Find bar / first card while adding — check in the app. Row 2 open (likely).
