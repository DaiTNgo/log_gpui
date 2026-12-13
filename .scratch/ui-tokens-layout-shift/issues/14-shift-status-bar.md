# 14: Layout shift in the status bar

**What to build:** Counts, the Follow chip and the state text change in place: nothing else in the status bar moves as numbers tick or the tab changes.

**Blocked by:** none

**Status:** ready-for-human

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `status_bar.rs:142`, chip at `live/ui.rs:214-245` | Lines arrive while scrolled up, the end is reached, Pause, a switch to a Static tab | "Following" ↔ "Follow ↓ 1,204 new" ↔ nothing: the Log Format chip, the line info, the match position and the toast move 7 pt a digit, up to about 85 pt | A fixed-width slot, kept empty when there is no chip | sure |
| 2 | `status_bar.rs:72` | Error and warning counts tick, "–" becomes a number, a tab switch | The warnings chip, the "Live · prod-2" text and the Filter chip move a digit at each rollover | A min width per count, mono or tabular digits | likely |
| 3 | `status_bar.rs:96`, `:106`, text at `live/ui.rs:248` | "Reconnecting … try 3 in 4 s" ticks each second, "Paused · N waiting" counts | The Filter chip after it moves | The Filter chip before the state text, or a min width | sure (only while the chip shows) |
| 4 | `status_bar.rs:113-126` | The selection crosses a digit boundary, the mode changes, the live line count grows | The match position and the toast move | Min width, right-aligned | sure |
| 5 | `status_bar.rs:139` | A tab switch ("Auto-detect" vs a format's name) | The line info and match position move | Min width on the chip, or accept | sure, low |
| 6 | `status_bar.rs:198` | A long toast | No max width or truncation: it may push or cover the left group | `max_w` and truncate | unsure |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

## Comments

2026-12-13, agent: Rows 1, 3, 4 fixed (ee19fa3), plus 1d19428: the note shrinks so reserved slots never push the right buttons under the dock footer. Open: 2, 6 (need the app); 5 (Log Format name min width) owner to decide.
