# 12: Parallel work on a thread pool (rayon)

**What to build:** Parallel row work (Filter, Search, counts, block scanning while Indexing, parallel parsing of a text file) runs on a `rayon` thread pool instead of spawning new OS threads with `thread::scope` on every call, which today happens on almost every keystroke. Results, the small-input cutoff, cancellation, the "blocks around the cursor first" order and step callbacks are unchanged. `rayon` is a new dependency for log_nsh.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The shared parallel helpers use rayon; per-call thread spawning is gone
- [ ] The continuation-line fix-up after parallel parsing is unchanged
- [ ] Before/after numbers for Filter and Search on a large file are recorded; no regression
- [ ] Indexing still reads the blocks around the cursor first
