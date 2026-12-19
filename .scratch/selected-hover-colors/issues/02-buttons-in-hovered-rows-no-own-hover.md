# 02 Buttons inside hovered rows show no hover of their own

Status: done (in the working tree, not committed)

A `box_btn` / `pressable()` placed in a row that is itself `.hover_bg()` paints HOVER on HOVER: pointing at the
button changes nothing. `hover_in_hover_bg()` / `inner_box_btn()` (`kit.rs:757-767`) paint a darker ground for this;
they are used in `tab_bar.rs`, `left_dock.rs:106` and, since this session, the ⋯ of Files rows.

Sites found (inner button plain `box_btn` / `pressable`, row has `.hover_bg()`):

- `right_dock.rs:455-488`: the Filter's column rows; row `.hover_bg()`, inner "Remove the column from the Filter" `box_btn`.
- `right_dock.rs:684-705`: Text Highlight rows; row `.hover_bg()`, inner "Remove the highlight everywhere" `box_btn`.
- `right_dock.rs:940-950` (and the pin button above it): the Highlight rule row; check whether the row hovers, if so same defect.
- `right_dock.rs:397-401`, `:891`: rows with `.hover_bg()` and inner controls; check.
- `commands/dock.rs:221-229`: `.hover_bg()` row whose "⋯" (`more_dots`) is the same view; fine, but `commands/dock.rs:381` row may hold inner buttons; check.
- `history.rs:382`: the × of a history entry uses `hover_bg()` (HOVER) inside a row that hovers `ROW_HOVER`; visible (HOVER is darker) but weak, 1.05–1.12 step; use `hover_in_hover_bg()`.
- `bookmarks.rs:200-208`, `:226-234`: the × of a bookmark line has *no* hover at all inside a hovering line; give it `hover_in_hover_bg()`.

Check: in log_nsh Light and One Light, hover each inner button: its square must be visibly darker than the row's.

## Comments

2026-12-19: done. `inner_box_btn` (stronger hover) now in `right_dock.rs` (column ×, Text Highlight ×, rule pin and ×), `commands/dock.rs` `small_btn` (pin, ⋯, close), `history.rs` ×, `bookmarks.rs` × (it had no hover; both lines). `right_dock.rs:401` (a plain menu item) had no inner button: not a defect.
Not checked in the app.
