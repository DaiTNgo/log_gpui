# 04: Syntax Color is worked out once per row kept

**What to build:** Drawing a row again does not tokenize its MESSAGE again. Today `search::painted_message` calls `file::spans_of` (the whole line through `tokenize`) every time the row is bound: another line chosen draws two rows again (`nsh-smooth-scroll/04`), a Search typed or a Marker added draws every row on screen again, and a scroll back over rows kept binds them again. On a long line (`full-message/01`) that is the whole line each time.

- Keep each row's Syntax Color spans with the row in `grid::Cache` (made the first time the row is drawn, dropped with its block); the same for the Focus Pane's rows.
- Syntax Color switched off: none made. Settings' switch and a theme change (colors, not spans) still show at once.
- Whole line, every time: nothing is tokenized only in part.

Parent: `.scratch/row-draw-cost/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** resolved (branch claude/rdc-04-syntax-once-b930d2)

- [x] Another line chosen, a Search typed, a scroll back over kept rows: `spans_of` is not called for rows already drawn (a counter in `probe`, as `parsed` is counted).
- [ ] Colors are the same as before, with the light and dark themes.
- [ ] `frame_probe` before and after, and with lines of 100 KB, in the Comments.

## Comments

**2026-12-13** — Done on branch `claude/rdc-04-syntax-once-b930d2` (commits `1c51cdb` bench, `31f0ae6` code); not merged.

What changed:
- `file::ParsedRow` has `syntax: Syntax`: the token kinds (not colors) of its MESSAGE and of its stored line, each in a `OnceLock`, made the first time the row is drawn with Syntax Color on (`message_syntax`, `line_syntax`). The rows live in `grid::Cache` and the Focus Pane's `LinesRead`, so the kinds are kept with the row and dropped with its block. Syntax Color off: none made. Each draw colors the kinds from the palette in use, so a theme change (which builds the windows again) shows at once with no stale colors.
- `search::painted_message` and the Focus Pane's `painted` take the row's spans instead of calling `spans_of`. The Focus Pane colors the whole stored line for a stack trace line, as before.
- The whole text goes to `tokenize` as before. Note: `log_core::syntax_color::tokenize` itself colors only the first 4096 bytes (`MAX_TOKENIZE_BYTES`), a cap that was there before this ticket: a 100 KB line keeps its default color past 4 KB, exactly as before. Left as is (log_core, out of scope); a ticket of its own if the whole line should be colored.
- `probe::Counts::row_syntax`: a row's text tokenized for Syntax Color.
- `frame_probe`: `LOG_PROBE_LINE_BYTES` (long lines), `LOG_PROBE_STEP_MS` (time between wheel steps), and a "wheel back" phase (a notch down and up over rows kept).

Tests run (all pass): `grid::tests::syntax_color_is_worked_out_once_per_row_kept`, `focus_pane::tests::syntax_color_is_worked_out_once_per_line_kept` (another line chosen, a Search typed, a scroll back: 0 tokenized), the lib tests of `grid::`, `focus_pane::`, `search::`, `file::`, `probe::`, `layers::`; `tests/row_redraws.rs` (now also `row_syntax == 0` for a line chosen in either view and for a Search typed); `tests/syntax_kept.rs` (new: the same colors as `spans_of` in log_nsh Light and in a bundled dark theme, recolored on a theme switch with nothing tokenized again, a ~100 KB line); `tests/smoke.rs`, `tests/settings.rs`.

Measurements not finished, at the user's request (benches stopped). The numbers so far are NOT comparable: the machine was loaded by the other sessions' builds (load average ~57 during the "before" runs, ~16 later). Kept for the record (1M rows, 1600x1000, CoreText, row ids off; median/p99 ms per frame, µs/row):
- before: wheel 3 rows 0.93/3.00 (40.7 µs/row), wheel 20 rows 3.10/7.85 (29.5), drag new rows 11.97/149.88 (81.4), wheel back 0.91/2.88 (31.6)
- after: wheel 3 rows 0.40/0.83 (20.7), wheel 20 rows 1.57/2.40 (15.3), drag new rows 6.93/7.59 (12.7), wheel back 0.42/0.83 (16.6)
- lines of 100 KB (2000 rows, `LOG_PROBE_STEP_MS=150`), drag new rows: before 2708/2993 ms (10397 µs/row), after 587/641 ms (2328 µs/row). The wheel phases made no frames with long lines (the wheel did not scroll the rows; not looked into).
To finish: run `bench/frame_probe` before (`1c51cdb`: main plus the bench change only) and after (`31f0ae6`) back to back on a quiet machine, the default and `LOG_PROBE_LINES=2000 LOG_PROBE_LINE_BYTES=100000 LOG_PROBE_STEP_MS=150`, and check the colors by eye in a light and a dark theme.
