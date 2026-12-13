# 07: Bounded backpressure and O(N) streaming for Remote Files, Remote Commands, and Archives

**What to build:** Streaming high-throughput Remote Files, Remote Commands, Remote Full Reads, and unpacking large Archives stay bounded in memory and free of quadratic CPU stalls. Remote streaming pipelines use bounded channels with natural backpressure and chunked flushing so fast producers cannot grow RAM without limit; compressed remote full reads skip timestamp parsing when no time range is active and throttle elapsed-time clock checks; Remote Command resume deduplication runs in O(1) amortized time instead of O(M²); backward backfill accumulates blocks without O(B²) buffer copying and newline rescanning; and Archive Cache unpacking avoids per-file `fsync` stalls and deduplicates tar entries in O(N).

Parent: `.scratch/nsh-core-performance/PRD.md`

**Blocked by:** 02: Zero-allocation fast-path parsing and indexing hot loops.

**Status:** done (merged into main 2026-12-13)

- [ ] Remote File, Remote Command, and Remote Full Read pipelines use bounded channels with backpressure, and Remote File polling flushes incremental chunks rather than accumulating unlimited new lines in one vector.
- [ ] Compressed Remote Full Reads skip timestamp extraction when no start/end time filter is set, use the lightweight zero-allocation timestamp parser when a time filter is set, and throttle progress clock checks.
- [ ] Remote Command resume boundary deduplication is O(1) amortized per line, and backward backfill prepends blocks without O(B²) byte copying or full-buffer newline rescanning.
- [ ] Archive Cache unpacking writes re-derivable cache files without per-file `fsync`, and tar entry traversal checks duplicates and targets in O(N) using hash sets.
- [ ] Remote streaming, resume, backfill, and archive tests pass, including tests covering large boundary deduplication and multi-block backward backfill.
