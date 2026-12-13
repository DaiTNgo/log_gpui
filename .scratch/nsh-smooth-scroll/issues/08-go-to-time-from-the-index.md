# 08: Go to time reads the Line Index

**What to build:** Go to time answers at once on a large file. Today `Space::first_at_or_after` parses rows from the start in chunks of 4096 until one is at or after the clock asked for: seconds on a file of millions of rows when the time is near its end.

- Find the row from `LineMeta.ts_us` (rows are in time order in a Log Space; a search by halves), then check the clock of the row found.
- Decide what a clock without a date means in a file of several days (today: the first row at or after it, from the top).

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** resolved

- [x] Go to a time near the end of a 3M-row file answers in milliseconds.
- [x] The row found is the one found today, for files of one day (`tests/go_to_time.rs`).

## Comments

- 2026-12-13: Not started.
- 2026-12-13 (done): `Space::first_at_or_after` now searches by halves over `LineMeta.ts_us` (the row's effective time; untimed head lines skipped), then walks to the first row with a time of its own, then reads that one row and checks that its clock (`clock_ms` of its time cell) equals its timestamp's clock. When it does not (a time with a zone/offset, a file without a Line Index, a time cell that is not a clock), it falls back to the old scan, kept as `first_at_or_after_by_reading`.
  - Decision: a clock without a date keeps today's meaning, the first row at or after it from the top. Done day by day: search the first timed row's day for that clock; if that day never reaches it, jump to the next row's day and search again (one search per day at most).
  - Measured (`LOG_PROBE_LINES=3000000 cargo test --lib space::tests::probe -- --ignored --nocapture`, 325 MB, 3,030,928 rows, a time 1 s before the last row): from the index 1.27 ms, by reading (as before) 12.29 s; same row (3029917).
  - Tests: new `space::tests::goes_to_time_from_the_index_as_reading_does` (three days with a skipped day, Continuation Lines, lines before the first time, two merged files, a zoned file) checks the index answer equals the reading answer for 13 clocks; `tests/go_to_time.rs` passes.
  - Not verified: files whose rows are not in time order (a single file that goes back in time) - the search assumes order, as the ticket says; the row-found check only catches a clock/timestamp mismatch, not disorder. `LogFile::first_at_or_after` (file.rs) still reads from the top; the app calls the Space one.
