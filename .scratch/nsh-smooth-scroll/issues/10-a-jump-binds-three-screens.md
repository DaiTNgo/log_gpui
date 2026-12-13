# 10: A jump of the scroll bar binds three screens of rows in one frame

**What to build:** Dragging the Main View's vertical bar over a large Log Space holds 120 fps. Measured by ticket 09 (`cargo bench --bench frame_probe`, macOS, Apple M4 Pro, 1M rows): every move of the bar lands on rows never read, and the frame binds ~115 rows (the ~38 on screen and one screen of overscan on each side, nsh's `OVERSCAN = 1.0` in `nsh-core` `core/list.rs`), ~1400 mount items: **7.8 ms median on the engine thread alone, 25% of those frames over 8.3 ms**, before the main thread makes and draws the views. Split: rows (the app) 2.3 ms, text shaping 1.5 ms, nsh render/layout/diff 4.1 ms. The wheel is fine (a 3-row step: 0.4 ms median, 1 ms p99).

- Bind fewer rows in the frame of a jump: only what shows now, the overscan in later frames (nsh paces overscan binds for JS lists, `take_paced_list_binds`; find out whether a Rust `virtual_list` can be paced, or ask nsh for it / a smaller overscan while the bar is dragged).
- Cheaper rows: ~12 mount items a row (cells, gutter, Syntax Color spans, a `format!` test id per cell); a jump reads ~3 cold blocks of 64 rows (~0.95 ms each), most of the rows' 2.3 ms.
- Measure again with the probe; and with `NSH_FPS=1` in the real window for the main thread (ticket 09's command).

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** resolved (both boxes met on macOS; fewer rows bound on a jump still needs nsh, see the comments)

- [x] `frame_probe`'s "drag, frames with new rows": p99 under 8.3 ms on macOS.
- [x] The wheel phases no slower than ticket 09's numbers.

## Comments

- 2026-12-13: Written from ticket 09's numbers (macOS only; the Cloud PC's may change the order of the costs).
- 2026-12-13: Cheaper rows done (branch `nss/10`); fewer rows bound needs nsh (question below). Left open: the 8.3 ms p99 could not be verified, the machine was under load 15-30 the whole session (other sessions compiling), and the bound fix is nsh's.

  **Fewer rows bound: nsh 0.8.1 has no way for a Rust `virtual_list`.** In `nsh-core` `core/mod.rs` (the list update, ~line 11985) `let paced = !self.components.is_virtual_list(id);`: only the runtime's (JS) lists leave their overscan to `take_paced_list_binds`; a component's own `virtual_list` binds the whole window in the commit (`ListState::update_window` with `paced == false`: every slot of viewport + `OVERSCAN = 1.0` viewport each side). `OVERSCAN` is a private const; `ListConfig` (what `ListLayout` sets: estimated size, columns, horizontal, inverted, scrollbar, content, follow_end(_animated), alignment, viewport) has no overscan or pacing field, and `VirtualList`'s own builders (keys, header/footer/empty, separator, sticky, initial scroll, viewability) none either. Not patched or vendored. Doing it in the app (placeholders for the overscan rows) is not sound: the row closure is called in index order (`binds[new..].sort_unstable_by_key`) and cannot tell which rows the viewport holds in the commit that binds them.
  **Question for nsh:** let a component's `virtual_list` be paced like the runtime's lists (e.g. `ListLayout::paced(true)`, or on by default): `urgent_span` already treats a step longer than the viewport as a jump and binds only the viewport (~38 rows here, a third of today's 115), the overscan following in later turns. Or `ListLayout::overscan(viewports)`. Either is what this ticket needs to bind fewer rows on a jump.

  **Cheaper rows (done):**
  - The rows' test ids (`row-N`, `gutter-N`, `cell-time-N`, `cell-level-N`, `cell-module-N`, `msg-N`) only in builds for tests (`grid::RowId`, `testing` feature). Each is a mount item every bind sends to the platform: 6 of a row's ~12 (1427 -> 737 mount items in a jump frame). Tests keep them (the integration tests build with `testing`); the frame probe switches them off (`probe::without_row_ids`) to measure the app as shipped, and finds the file open by its first row's time instead of `id:row-0`; `LOG_PROBE_ROW_IDS=1` keeps them.
  - Reads: `Space::parsed` reads the rows it is asked for in one go per run of a file's lines (`log_core` `IndexedFile::entries_in` / `ParsedFile::entries_in`, new: the lines the Row Cache lacks, not rounded out to 256 as `entry` does). A cold block of 64 rows: 0.69-0.74 ms -> 0.14-0.17 ms (the 256-line read it was, ~2.7 µs a line; `space::tests::probe_open_of_a_large_file`, same load, run back to back). A jump's ~2-3 blocks: ~0.4-0.5 ms instead of 1-2 reads of 256 lines (0.7-1.4 ms). Backward Next/Previous Error (`palette_ui`) now reads 4096-row chunks as forward does (a row read alone no longer brings its 256 neighbours).
  - Gutter: no empty text for the triangle on rows without a marker (an 8-wide view instead), and the Bookmark bar a plain child instead of a `when` on a constant. Same look.
  - Not done: fewer views per cell / Syntax Color spans (the look would change); the gutter built once per cell (its test id changes with the row in test builds).

  **Numbers** (`cargo bench --bench frame_probe`, macOS M4 Pro; base = `main` at 60ab6ba, new = this branch; the binaries run alternately, 4 rounds, load average 15-20 throughout, so everything is inflated ~2x and p99 is noise; ticket 09 measured base quiet at 7.83 / 9.54):

  | drag, frames with new rows | median ms | p99 ms | > 8.3 ms | rows med | text med | layout med | mount items |
  |---|---|---|---|---|---|---|---|
  | base, 4 rounds | 8.14 / 8.53 / 11.31 / 15.51 | 10.45 - 40.16 | 35-77 | 2.39-3.85 | 1.60-2.48 | 4.15-7.97 | 1427 |
  | new, 5 rounds | 8.59 / 8.59 / 9.57 / 10.36 / 5.56 | 6.96 - 34.16 | 0-62 | 1.48-2.26 | 1.46-1.97 | 2.64-5.24 | 741 |
  | new with row ids, 4 rounds | 7.12 / 8.19 / 8.66 / 9.06 | 10.89 - 31.84 | 20-78 | 1.78-2.19 | 1.53-1.94 | 3.83-5.02 | 1431 |

  The one new run in a quiet moment (load dropped between runs): **median 5.56, p99 6.96, 0 frames over 8.3 ms** (rows 1.48, text 1.46, layout 2.64), against base quiet 7.83 / 9.54 / 25% over (ticket 09). Under the same load, rows went from ~2.4-3.9 to ~1.5-2.3 ms and the mount items halved; text is unchanged (the same texts are shaped).

  Wheel (same runs): 3 rows median 0.44-0.87 new vs 0.47-0.93 base, 0-1 frames over; 20 rows median 1.42-3.81 new vs 3.14-4.10 base, mount items 251 -> 131. Not slower.

  **To verify (open):** run `cargo bench --bench frame_probe` on a quiet machine (nothing compiling) a few times: the first box holds if "drag, new rows" p99 < 8.3. Not measured: the main thread (`NSH_FPS=1` in the real window, ticket 09's command; fewer mount items help it most) and the Cloud PC.

  Tests: lib (201) and main_view_scroll, smoke, row_redraws, live_row_redraws, search, filter_highlights, focus_pane, bookmarks, columns, time_deltas, palette, go_to_time, view_navigation, no_literals, kept_bookmarks, bookmark_lists pass; `cargo check` of the app (no `testing`) has no warnings; `log_core` `index::file::tests::entries_in_reads_what_entry_reads` (new) passes.
- 2026-12-13: Verified on a quiet machine (user's run, macOS, `bench` profile, main at 8d8c843, row test ids off):

  | phase | frames | median | p99 | max | > 8.3 ms | rows med/p99 | text med/p99 | layout med/p99 | rows/f | items |
  |---|---|---|---|---|---|---|---|---|---|---|
  | wheel 3 rows | 400 | 0.24 | 0.43 | 0.45 | 0 | 0.03/0.18 | 0.05/0.09 | 0.15/0.24 | 3.0 | 20 |
  | wheel 20 rows | 303 | 1.25 | 1.76 | 6.89 | 0 | 0.21/0.40 | 0.29/0.40 | 0.72/0.98 | 20.2 | 130 |
  | drag the bar | 170 | 0.02 | 6.54 | 6.68 | 0 | 0.00/1.48 | 0.00/1.61 | 0.02/3.61 | 56.8 | 367 |
  | drag, new rows | 84 | **5.59** | **6.60** | 6.68 | **0** | 1.30/1.49 | 1.51/1.63 | 2.74/3.62 | 115.0 | 741 |

  Against ticket 09 (7.83 / 9.54, 25% over): p99 under 8.3 ms with no frame over, so both boxes hold; the wheel is faster (3 rows p99 0.99 -> 0.43, 20 rows p99 4.57 -> 1.76). Still not measured: the main thread (`NSH_FPS=1` in the real window) and the Cloud PC (ticket 09). Follow-up outside this app: ask nsh for `ListLayout::paced(true)` or `ListLayout::overscan(..)` for Rust `virtual_list`s (~38 rows bound on a jump instead of ~115).
