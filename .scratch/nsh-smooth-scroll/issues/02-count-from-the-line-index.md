# 02: Counting Error / Warn reads no line

**What to build:** Opening a Log Space takes about as long as Indexing its files. Today `Space::count` (`crates/log_nsh/src/space.rs`) reads and parses every row again, on one thread, through the Row Cache, only to count Error / Warn for the status bar and the ruler and to find the first and last clock: 6.8 s for 1M rows, after an Indexing of 0.18 s. `Space::alone` (a File View) pays it again.

- The level of each row comes from `LineMeta.level` of the Line Index (a Continuation Line has none there, as the parsed row has none).
- The first and last clock: read only rows that have a time, from either end.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** needs-triage

- [ ] Opening a 1M-row file takes under 0.5 s in an optimized build (probe).
- [ ] Errors, warns, first and last clock equal what reading every row gives, for one file and a merged Log Space, with stack traces that name a level and lines before the first time.
- [ ] Rows appended to a Live Log Space are still counted without the rows before.

## Comments

- 2026-12-13: A patch is in the working tree: open of 1M rows 0.23 s; test `counts_from_the_index_as_the_rows_read_show`. Behaviour change to decide: the clocks are looked for among the 64 rows with a time at either end, not the whole file; a file whose first 64 timed rows have no readable clock gets no first clock (Go to time then says it has no time).
- 2026-12-13: The patch is kept (user's decision). Not committed yet.
