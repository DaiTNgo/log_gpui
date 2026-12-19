# 04 Tokens made for BG used on DOCK / CHROME / WELL: lighter than their ground, or the same

Status: done (in the working tree, not committed)

`SELECTED`, `ACCENT_WASH`, `ROW_HOVER` are blends of BG. On a theme whose DOCK is *darker* than BG (One Light
DOCK #EBEBEC, Ayu Light, Gruvbox Light) they are lighter than DOCK; on log_nsh Light they are almost DOCK
(ROW_HOVER 1.010, ACCENT_WASH 1.011, SELECTED 1.048); on One Dark SELECTED vs DOCK is 1.008. `ACCENT_ROW` vs CHROME/WELL
is 1.006–1.06, `ACCENT_SOFT` vs DOCK is 1.003 (Ayu Light) and 1.037 (One Light).

Uses on a non-BG ground (grounds read from the code; verify each):

- DOCK: `left_dock.rs:128`, `:605` (`ACCENT_SOFT` selected sidebar row), `devices/files.rs:157` (toolbar tool `on`, `ACCENT_SOFT`), `right_dock.rs:324` (`ACCENT_SOFT`), `devices/files.rs:1641`.
- CHROME (tab strips, title bar, footers): `view_bar.rs:238` (`ACCENT_SOFT`), `tab_bar.rs` toggles, `inspector.rs:65`, `inspector.rs:153` (`HOVER` as the current row ground).
- WELL (Bottom View island): `bottom/*` uses `pal::blend(ground, FG, …)` for hover (the right pattern); its selected tab/rows should be checked against WELL, where ACCENT_ROW is 1.006–1.15.

Fixed in this session only for Files rows (`ACCENT_ROW` on DOCK).

Suggested direction: make "selected on ground G" and "hover on ground G" functions of G (as `pal::hovered(ground)` is
for hover) instead of tokens derived from BG: `pal::selected_on(ground)` = blend of ground toward ACCENT at a fixed
ratio. Then sites say which ground they sit on, and a theme with any DOCK/CHROME stays readable. Add the contrast test
from ticket 03 for DOCK, CHROME and WELL too.

## Comments

2026-12-19: done, at the token and at HOVER.
- `ACCENT_SOFT` and `ACCENT_ROW` are kept 12 apart from BG, DOCK, CHROME and WELL in every theme (was 6.9 on Gruvbox Dark DOCK, 8.3 on One Dark CHROME/WELL, 11 on Gruvbox Dark Soft CHROME/WELL). `ACCENT_TEXT` is lifted after, as before.
- A solid HOVER cannot differ from every ground (it was 3.5–10 away from CHROME and WELL in all themes: hover on a tab strip or the Bottom View was nearly invisible). `hover_bg()` (so `pressable()`, `box_btn`, `row_btn`) is now `FG` at 11% over whatever ground is behind it (`pal::hover_overlay`, `alpha::HOVER_OVERLAY`). The solid `pal::HOVER` stays for places that paint a current row (`inspector.rs`) and the text-reads-on-ground test.
- Files rows use `ACCENT_ROW` as before; the floor keeps it visible on DOCK.
- Not done: a per-ground `selected_on(ground)` function. The token floors cover every ground the app paints on, so it was not needed; add it if a new ground appears.
Not checked in the app: the overlay changes every hover a little (it is neutral FG, where HOVER was blue-tinted in log_nsh Light).
