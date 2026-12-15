# 02: Focus row built from the Main View's row

Status: resolved

**What to build:** A Focus Tab line is drawn by the same function as a Main View line (`grid::parsed_row`), with what only the Focus Tab needs passed in, instead of `focus_pane::row` re-building every column. Likewise `focus_pane::painted` becomes `search::painted_spans` with an optional Find layer, not a copy of it.

What the Focus row needs on top of `parsed_row`:

- a Find layer (finds and the find stood on) over the Search layer;
- the list place `at` apart from the line `n`, and the file's own line number (`space.place(n)`);
- the pane's Gutter (`pane_gutter`, `fp-` ids);
- a Continuation Line drawn as "_" in every column but MESSAGE, MESSAGE showing the whole stored line;
- `fp-` prefixed cell names and row ids (tests rely on them).

## Differences found (code, 2026-12-15)

- **LEVEL weight:** the Main View makes LEVEL semibold on a line with a Level Marker; the Focus row does not.
- **Current Match strength:** the Main View paints a Match stronger on the current line (`hit_bg(c, current)`); the Focus row always uses `hit_bg(c, false)`.
- **Value Colors** read once per row draw (`untracked`) in the Focus row, from a `Look` in the Main View; see 04.
- Each column's color, `CellText` and `CellAt` logic is duplicated, so any later change to the Main View's columns has to be made twice (ADR-0021/0022 already rely on both following the Columns section).

## Acceptance

- [x] `focus_pane::row` is gone or a thin call into the shared row; no per-column `match` left in `focus_pane.rs`
- [x] `focus_pane::painted` is gone; one painter handles Syntax, Search, Find and Markers
- [x] LEVEL weight and current-line Match strength are the same in both views
- [x] Focus row tests (`fp-row-N`, `fp-msg-N`, `fp-N-find-K`, `fp-N-hit-K`) still pass
- [x] Draw cost of a Focus row is not worse (`row-draw-cost` probes)

## Answer

A Focus Tab line is drawn by `grid::parsed_row` with an optional `PaneRow`; `search::painted_spans` is the one painter with an optional `Finds` layer; `focus_pane::row`, `painted` and `fp_name` are gone (commit 1fbbcf52). LEVEL weight and current-line Match strength now agree in both views. Tests and the running app checked by the owner 2026-12-15.
