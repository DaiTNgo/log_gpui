# 03: A cell's text selection handler holds no copy of its text

**What to build:** Binding a row does not copy each cell's text into its selection handler. Today `grid::text_cell` copies `name` and `shown` into the `on_text_selection_change` closure of every cell, each time the row is bound, in the Main View and the Focus Pane (`focus_pane.rs` uses it too). For MESSAGE that is one more copy of the whole line; text is selected rarely, rows are bound all the time.

- The handler keeps what finds the text again (the row `n`, the cell, `CellAt`) and reads it when a selection comes (from the row cache, `grid::with_row`, or the Focus Pane's own).
- What `Ws::text_selected` gets, and so Markers, Highlights, Copy and the Selection Menu, stays exactly as today.

Parent: `.scratch/row-draw-cost/PRD.md`

**Blocked by:** None (can start immediately). Simpler after 02 (the text is a stretch of `raw`).

**Status:** resolved (branch claude/rdc-02-03-no-copies-d0ebe7)

- [x] No `String` of the cell's text is made per bind for the selection handler.
- [x] Selecting text in any cell of both views, then M, H, ⌘C and the Selection Menu, works as before (existing tests pass).

## Comments

- 2026-12-13: Done on `claude/rdc-02-03-no-copies-d0ebe7`, commit 718d790 (after 02). `grid::text_cell` takes a `grid::CellText` instead of `&str`: the row's stored line (`raw`, a shared `SmolStr`: a count, no copy) with the cell's `file::Cell`, or the file's shared name (SOURCE). The handler reads the text from it when a selection comes; nothing is read from the row caches (`grid::with_row`, the Focus Pane's), so a selection never locks them. The name is a `Cow<'static, str>`: borrowed for the fixed cells and for a field present in the row (`ParsedRow`'s keys are `&'static`); made only for a field column the row does not have (Main View) or for a field in the Focus Pane (`fp-<key>`). A stack trace line's MESSAGE in the Focus Pane is its whole line (`CellText::line`). `Ws::text_selected` gets the same `n`, name, text and `CellAt` as before.
- 2026-12-13: New UI test `tests/cell_selection.rs` (headless): text selected in LEVEL and MESSAGE of the Main View and of the Focus Pane, then ⌘C copies it, M says "Marked" and paints the Marker over the whole MESSAGE (one stretch, where it is in the line), H says "Highlighted everywhere". The Selection Menu was not driven: nsh-testing 0.9.0 does not show a selectable view's menu (a right click opens the row's own menu); it reads the same selection (`text_sel`) as M and H. Not checked in the running app. Also passing: UI tests `focus_pane`, `inspector`; the lib tests listed in 02.
