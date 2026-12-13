# 07: A Live batch does not draw the rows on screen again

**What to build:** Following a Live Log Space holds the frame rate. Each batch (up to 10 a second) sets `file` to a new `Space`; every row reads `file`, so every row on screen is built again, and the row blocks are read again (the build changed). `Space::appended` also clones the levels of every row, the view rows and the `SpaceIndex` per batch, and counts the ruler's stretches over every row.

- Rows whose content did not change are not built again (a memo of the row's data keyed by the space and the row, or a signal for the row count apart from `file`).
- `appended` shares what does not change with the space before it.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** 02, 04

**Status:** needs-triage

- [ ] With a Live Log Space of 500k rows taking 10 batches a second, a batch builds only the new rows.
- [ ] A batch copies nothing that grows with the Live Window.
- [ ] Breaks, Time Gaps and Follow behave as before (`tests/live.rs`, `time_deltas_live.rs`).

## Comments

- 2026-12-13: Not started. The riskiest of these: many things read `file` inside a row (columns, paints, Bookmarks, Breaks).
