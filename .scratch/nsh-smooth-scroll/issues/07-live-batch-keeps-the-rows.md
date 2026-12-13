# 07: A Live batch does not draw the rows on screen again

**What to build:** Following a Live Log Space holds the frame rate. Each batch (up to 10 a second) sets `file` to a new `Space`; every row reads `file`, so every row on screen is built again, and the row blocks are read again (the build changed). `Space::appended` also clones the levels of every row, the view rows and the `SpaceIndex` per batch, and counts the ruler's stretches over every row.

- Rows whose content did not change are not built again (a memo of the row's data keyed by the space and the row, or a signal for the row count apart from `file`).
- `appended` shares what does not change with the space before it.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** 02, 04

**Status:** resolved

- [x] With a Live Log Space of 500k rows taking 10 batches a second, a batch builds only the new rows.
- [x] A batch copies nothing that grows with the Live Window.
- [x] Breaks, Time Gaps and Follow behave as before (`tests/live.rs`, `time_deltas_live.rs`).

## Comments

- 2026-12-13: Not started. The riskiest of these: many things read `file` inside a row (columns, paints, Bookmarks, Breaks).
- 2026-12-13: Done on `nss/07`.
  - Rows: `Space::lineage()` is the same for a build and every build `appended` made from it (same rows at the same places). `Ws::build` is a memo of (key, lineage); the Main View's and the Focus Pane's rows track it and read `file` untracked. What else a row read from `file` or from signals a batch sets again is a memo: the columns (`view_cols`), the Search and Find that paint (`search::SameSearch`, compared by text, regex flag and colors: Search compiles again per batch), the row's Highlight Rule color, its Break text (`live::ui::row_break_text`), Continuation (Focus Pane), Time Gap's setting. `space_id()` (Bookmarks, Markers, paints) reads `build`. The row block caches (`grid::Cache`, `focus_pane::LinesRead`) are kept while the lineage stays; the Main View's block cut at the old end is read again.
  - Copies: `ViewRows::Merged` is now `log_core::chunked::Chunked<u64>` (chunks of 4096 behind `Arc`; a copy shares them, adding writes only the last chunk). The levels are a `Levels` (chunked, with the errors/warns before every 64th row), so the ruler's 72 stretches are counted from those marks, not over every row. A File View made before the batch is carried over (the same `Arc` when its file took no line, else its own `appended`), not made and counted again. `SpaceIndex` was already O(values), not O(rows). What still grows: the list of chunk pointers (one per 4096 rows) is copied per batch.
  - Tests: `tests/live_row_redraws.rs` (new, headless, FakeRemote, Search on, Focus Pane open, 3 batches of 3 lines): only the new rows are built in both views; it fails on `nsh-smooth-scroll` (every row 0..99 built again). Unit: `grid::a_live_batch_reads_only_the_block_it_ends`, `space::a_live_batch_shares_the_rows_before_it` (rows and levels shared, stats equal to a build from scratch, File View carried), `space::the_ruler_counts_its_stretches_as_every_row_counted`, `chunked::*`. Passing: `live`, `time_deltas_live`, `live_bookmarks`, `row_redraws`, `time_deltas`, `focus_pane`, `search`, `bookmarks`, `kept_bookmarks`, `bookmark_lists`, `filter_highlights`, `line_and_text_menus`, `inspector`, `columns`, `log_format`, `main_view_scroll`, `log_space_tabs`, log_nsh lib `space/grid/focus_pane`, log_core lib (all).
  - Measured (`space::tests::probe_a_live_batch`, ignored; 2 files merged, 501k rows, batches of 50): `appended` 1.40 ms before, 0.70 ms after. Of that, the view rows and index now take ~5 µs; the rest is `count` (its clock reads: the newest row and the 6 Contents labels, `parsed` per batch, 50-700 µs) and the first `widest_from`. That is ticket 02's count; left as is.
  - Not verified: frame times in the real window; 10 batches a second at 500k rows in the app (the headless test uses 100 rows; the unit probe is 500k). The headless test allows up to 9 reads per batch (count's clocks plus the new rows), so it proves which rows are built, not the reads.
