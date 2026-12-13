# 06: Move Live Log Space pumping, window trimming, and rebuilds off the UI thread

**What to build:** Following busy Live Log Spaces (local, remote, or command output) keeps the UI thread free for 60/120 fps interaction even during bursts or Live Window trims. Draining incoming Live batches, indexing new bytes, trimming the Live Window, and building updated `Space` snapshots happen on a background worker that publishes finished snapshots to the UI; incremental Live appends avoid deep-cloning unchanged column spelling tables in multi-file Filter Indexes; and routine Live updates do not trigger synchronous Terminal filesystem checks on the UI thread.

Parent: `.scratch/nsh-core-performance/PRD.md`

**Blocked by:** 01: Concurrent disk reads, faster cold-block fetch, and O(1) Row Cache eviction; 02: Zero-allocation fast-path parsing and indexing hot loops.

**Status:** done (merged into main 2026-12-13)

- [ ] Live Log Space batch draining, file indexing, Live Window trimming, and `Space` snapshot construction run off the UI thread; the UI thread only swaps in the ready snapshot and updates lightweight status info.
- [ ] Multi-file Filter Index incremental append only rebuilds columns whose underlying file column changed rather than deep-cloning and rebuilding every column's spellings on each tick.
- [ ] Routine Live batch updates do not run synchronous directory/file metadata checks for the Terminal panel on the UI thread.
- [ ] Live Log Space tests (including `live_row_redraws` and Live Window trim) pass, and sustained high-rate Live ingestion does not stall UI frame delivery.
