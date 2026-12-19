# Selected and hover colors: review of log_nsh

Status: needs-triage

Found 2026-12-19 while fixing Files (the selected row was a 5% tint, lighter than the gray DOCK around it,
and the ⋯ button's hover equalled the row's hover). This is the review of the rest of the project for the same
class of defect. Only `log_nsh` (and `log_core::zed_theme` where the tokens are made); log_gpui is ignored.

## What was measured

A throwaway probe (deleted afterwards) printed, for every built-in theme (log_nsh Light, One Dark/Light,
Ayu Dark/Light/Mirage, Gruvbox Dark/Dark Hard/Dark Soft/Light/Light Hard/Light Soft), the WCAG contrast ratio of
each selected/hover token against each ground (BG, DOCK, CHROME, SUNK, WELL, CONSOLE) and whether the token is
lighter (+) or darker (−) than that ground. Raw output: `contrast-by-theme.txt` in this folder (each line `token hex: ground ratio±`); numbers quoted below.

Key numbers (ratio 1.00 = identical):

| Token | against BG | against DOCK | against CHROME / WELL |
|---|---|---|---|
| ROW_HOVER | 1.05–1.12 | 1.01–1.17 | 1.06–1.52 |
| SELECTED | 1.07–1.17 | 1.01–1.11 (One Dark 1.008, log_nsh Light 1.048) | 1.03–1.42 |
| ACCENT_WASH | 1.05–1.11 | 1.01–1.15 (log_nsh Light 1.011) | 1.06–1.49 |
| ACCENT_ROW | 1.21–1.75 | 1.09–1.40 | **1.006–1.15** (log_nsh Light 1.060, One Light 1.006) |
| ACCENT_SOFT | 1.15–1.40 | **1.003** (Ayu Light), 1.04 (One Light) | 1.05–1.23 |

On the light themes with a gray DOCK (One Light, Ayu Light, Gruvbox Light) SELECTED, ACCENT_WASH and ROW_HOVER
are *lighter* than DOCK: a selected row looks less selected than its neighbours. That is the Files screenshot.

## Why it happens

1. `ROW_HOVER`, `SELECTED`, `ACCENT_WASH` are made as tints of BG (`zed_theme.rs`: `toward(accent, 0.05/0.07)`,
   `mix(fg, bg, 0.04)`), but are painted on DOCK, CHROME and cards as well as BG.
2. Many selectable rows are `pressable()`/`row_btn()`, which already paint HOVER under the pointer. The row's own
   selected `.bg(...)` is replaced by it while the pointer is on the row.
3. A button inside a row that already shows HOVER paints the same HOVER: its hover cannot be seen
   (the helpers `hover_in_hover_bg()` / `inner_box_btn()` exist for this and are used in few places).

## Issues

- 01 selected rows lose their color under the pointer
- 02 buttons inside hovered rows show no hover of their own
- 03 SELECTED / ACCENT_WASH / ROW_HOVER are too faint to be the only sign of a state
- 04 tokens made for BG used on DOCK/CHROME/WELL: lighter than their ground, or equal to it
