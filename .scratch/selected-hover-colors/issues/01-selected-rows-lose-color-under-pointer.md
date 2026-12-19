# 01 Selected rows lose their color under the pointer

Status: done (in the working tree, not committed)

A row painted with a selected ground (`SELECTED`, `ACCENT_ROW`, `ACCENT_SOFT`) that is also `pressable()` / has
`.hover_bg()` / `.hover(ROW_HOVER)`: the hover ground *replaces* the selected one, so pointing at a selected row
makes it look unselected (HOVER is gray; on light themes it is darker than SELECTED but has no accent).
Correct examples already in the code: `kit.rs:869` (`hovered(ACCENT_SOFT)` when selected), `grid.rs:700`,
`palette_ui.rs:1060/1112`, `font_ui.rs:244`, `theme_ui.rs:276` (selected keeps ACCENT_ROW on hover),
`left_dock.rs:128` (selected rows have no hover at all).

Sites to fix (selected `.bg` + a hover that overrides it):

- `devices/files.rs` file row (~1730) and logcat row (~1406): `row_btn()` + `bg(ACCENT_ROW)`; hover = HOVER. (Just changed in this session: the selected tint is now visible, but still turns gray under the pointer.)
- `devices/dock.rs:242-245`: `bg(ACCENT_ROW)` + `.hover_bg()`.
- `picker_ui.rs:956-971` (ticked file row: `SELECTED` + `.hover_bg()`), `picker_ui.rs:714` (Options chip).
- `live/picker.rs:727-738`: `SELECTED` + `.hover_bg()`.
- `terminal.rs:717` (completion list, `row_btn()` + SELECTED) and `terminal.rs:1382` (Device list, same).
- `history.rs:356-357`: `SELECTED` then `hover(ROW_HOVER)`; ROW_HOVER is lighter than SELECTED on several themes, so hover *reduces* the selection.
- `settings.rs:872-873`: editing row `SELECTED` then `hover(ROW_HOVER)`, same.
- `left_dock.rs:605-606`: `ACCENT_SOFT` while the menu is open + `.hover_bg()`.

Suggested direction (decide in triage): one helper, e.g. `selected_row(on, base)` in `kit.rs`, that sets the
ground and the matching hover (`pal::hovered(ground)`) together, as `kit.rs:869` already does; then replace the
sites above. Do not fix site by site with new constants.

Check: for each site, hover a selected row in the log_nsh Light and One Light themes: it stays accent-tinted and
gets one step darker.

## Comments

2026-12-19: done. `kit.rs`: `row_hover_ground(selected, ground)` and `.hover_row(on, ground)` (selected keeps its tint, one step darker; else HOVER).
Applied at: Files file + logcat rows, `devices/dock.rs`, `picker_ui.rs` ticked file row, `live/picker.rs`, `terminal.rs` (completion, Device list), `history.rs`, `settings.rs`, `left_dock.rs` (menu open).
Not changed: `picker_ui.rs:714` Options chip and `live/edit.rs:740` chip: no hover ground of their own, nothing to override.
Not checked in the app (headless tests do not see colors).
