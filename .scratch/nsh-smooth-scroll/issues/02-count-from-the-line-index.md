# 02: Counting Error / Warn reads no line

**What to build:** Opening a Log Space takes about as long as Indexing its files. Today `Space::count` (`crates/log_nsh/src/space.rs`) reads and parses every row again, on one thread, through the Row Cache, only to count Error / Warn for the status bar and the ruler and to find the first and last clock: 6.8 s for 1M rows, after an Indexing of 0.18 s. `Space::alone` (a File View) pays it again.

- The level of each row comes from `LineMeta.level` of the Line Index (a Continuation Line has none there, as the parsed row has none).
- The first and last clock: read only rows that have a time, from either end.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** resolved

- [x] Opening a 1M-row file takes under 0.5 s in an optimized build (probe).
- [x] Errors, warns, first and last clock equal what reading every row gives, for one file and a merged Log Space, with stack traces that name a level and lines before the first time.
- [x] Rows appended to a Live Log Space are still counted without the rows before.

## Comments

- 2026-12-13: A patch is in the working tree: open of 1M rows 0.23 s; test `counts_from_the_index_as_the_rows_read_show`. Behaviour change to decide: the clocks are looked for among the 64 rows with a time at either end, not the whole file; a file whose first 64 timed rows have no readable clock gets no first clock (Go to time then says it has no time).
- 2026-12-13: The patch is kept (user's decision). Not committed yet.
- 2026-12-13: Committed on `nss/01-03`. Probe `space::tests::probe_open_of_a_large_file` in a release build (`cargo test --release`, this Mac, 107 MB, 1,010,310 rows): Indexing 62 ms; open (Indexing + count + widest) 71 ms; the count by reading every row, as before, 2.80 s; a cold block of 64 rows 0.60 ms. Test added: `rows_appended_to_a_live_space_are_counted_without_the_rows_before` (20,000 rows, then a warn, an error with a stack trace naming WARN, a DEBUG row appended to a Live source): counts and clocks equal reading every row, levels and ruler buckets cover every row, and `appended` reads under 1/20 of the old bytes (only the new rows and the few rows of the ruler's clock labels). Not verified: the real window, the Windows Cloud PC.
- 2026-12-13: **Decision for the user (not changed):** the first and last clock are looked for among the 64 rows with a time at either end (`CLOCK_TRIES`), not among every row. A file whose first (or last) 64 timed rows have no readable clock gets no first (last) clock, where reading every row found one further in; Go to time then says the file has no time. Keep 64, raise it, or fall back to a scan when none of the 64 has a clock.
