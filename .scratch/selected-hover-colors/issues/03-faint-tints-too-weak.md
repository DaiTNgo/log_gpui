# 03 SELECTED / ACCENT_WASH / ROW_HOVER are too faint to be the only sign of a state

Status: done (in the working tree, not committed)

Contrast of the three tokens against BG (the ground most of their uses sit on) is 1.05–1.12 in the light themes
(One Light SELECTED 1.073, ACCENT_WASH 1.051; Gruvbox Light SELECTED 1.073; Ayu Light 1.081/1.054). A selection that
differs from its ground by that little is easy to miss, especially on a non-retina or dimmed screen.

Where the tint is the only sign (no checkbox, no accent edge):

- `terminal.rs:717`, `:1382`: selected completion / Device row.
- `picker_ui.rs:714`, `live/edit.rs:740`: chips (border helps: ACCENT_BORDER).
- `history.rs:356`, `settings.rs:872`: picked / editing rows.
- `devices/browser.rs:620`: ticked browser tab row = `ACCENT_WASH` on BG (1.05–1.07); there is a checkbox, so lower priority.
- `picker_ui.rs:961`, `live/picker.rs:727`: ticked file rows have a checkbox too: lower priority.

Not a problem (informational panels, bordered with ACCENT_WASH_EDGE/RING): `commands/dock.rs:98`, `:475`,
`terminal.rs:1183`, `:1636`, `:1688`, `live/ui.rs:88`, `commands/tab.rs:1022`. Keep them out of this ticket.

Suggested direction: give selection-as-only-sign sites `ACCENT_ROW` (already used by palette/font/theme lists and
Files) or a token derived to a minimum ratio against its ground; add a test next to
`text_reads_on_its_grounds_in_every_theme` (`log_core/src/zed_theme.rs`) that says "ROW_HOVER ≥ 1.06, SELECTED ≥ 1.1,
ACCENT_ROW ≥ 1.15 against BG in every theme" so a new theme cannot make them vanish.

## Comments

2026-12-19: done.
- `log_core/src/zed_theme.rs` `readable()`: `SELECTED` is kept 12 apart (RGB distance, hue included) from BG and `ROW_HOVER` 10 apart, each pushed toward accent / FG only as far as needed.
- Sites where the tint was the only sign now use `ACCENT_ROW` (+ `hovered(ACCENT_ROW)` under the pointer): `terminal.rs` completion list and Device list, `history.rs` picked entry, `settings.rs` editing row. Checkbox rows and chips keep `SELECTED`.
- The dense lists' hover (`ROW_HOVER` sites: history, live sources, bookmarks) is `hover_soft()`, an FG overlay at 5.5% (`pal::soft_hover_overlay`).
- Test: `states_show_on_every_ground_in_every_theme`. It measures RGB distance, not the contrast ratio: a blue tint on a gray ground has almost no lightness difference but is plainly visible (the ratio table in the PRD overstates ACCENT_ROW on CHROME/WELL).
