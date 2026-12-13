# 06: Tokens in the Main View and the right dock

**What to build:** The Main View and the right dock read every length, text size, weight and radius from `kit` tokens and builders. No look changes beyond the folds decided in 01.

**Blocked by:** 01, 02, 04

**Status:** ready-for-human

Files: `grid.rs`, `layers.rs`, `right_dock.rs`, what is left in `view_bar.rs`, `history.rs`, `view_nav.rs`. Literal lengths today (not counting 0 and 1): 237.

- [ ] No `px(<number>)` other than 0 and 1 in these files; a length that is truly one of a kind is a named constant with a reason
- [ ] No `FontWeight(<number>)` and no `text_size(px(<number>))`
- [ ] Hand-built bars, rows, buttons, fields and chips use the `kit` builders of 04
- [ ] Seen in the app before and after: the part looks the same apart from the folds of 01

## Comments

2026-12-13, agent: Code done (b715771, merged): 6 files at 0 literals. Left: look in the app; right dock not moved to `field_box`/`list_row`/`segment_btn` (sizes differ). Visible: scrollbar thumb active 45→50 %, Filter column names 1 pt left, header width 109→110.
