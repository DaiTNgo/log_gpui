# 08: Go to time reads the Line Index

**What to build:** Go to time answers at once on a large file. Today `Space::first_at_or_after` parses rows from the start in chunks of 4096 until one is at or after the clock asked for: seconds on a file of millions of rows when the time is near its end.

- Find the row from `LineMeta.ts_us` (rows are in time order in a Log Space; a search by halves), then check the clock of the row found.
- Decide what a clock without a date means in a file of several days (today: the first row at or after it, from the top).

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** needs-triage

- [ ] Go to a time near the end of a 3M-row file answers in milliseconds.
- [ ] The row found is the one found today, for files of one day (`tests/go_to_time.rs`).

## Comments

- 2026-12-13: Not started.
