# 01: Concurrent disk reads, faster cold-block fetch, and O(1) Row Cache eviction

**What to build:** Opening, scrolling, and searching large Log Spaces stay responsive without I/O serialization or cache-eviction pauses. Parallel Scan workers read from the same local file concurrently instead of waiting on a single file-handle lock, and UI cache misses no longer stall behind background scans. Reading a cold block of rows into the Row Cache drops the Line Index lock before performing disk I/O and parsing, decodes line lengths in a single pass, and reads file-level marks/streams once per block instead of per row. Evicting entries from the Row Cache runs in O(1) time without sorting the entire shard under a lock, and completing a trailing partial line in a Live file evicts only that single row instead of flushing every cached row for the file.

Parent: `.scratch/nsh-core-performance/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** done (merged into main 2026-12-13)

- [ ] Concurrent reads from the same local file source execute in parallel once the file handle is open, using a shared read lock on the fast path and an exclusive lock only when opening, releasing, or parking the handle.
- [ ] A Row Cache miss releases the file's Line Index lock before reading bytes from disk and parsing the block, decodes block line lengths in one pass, and acquires per-file marks/streams locks at most once per block rather than once per row.
- [ ] Row Cache eviction is O(1) per evicted entry with no full-shard sort under a mutex, and completing a partial trailing line during Live append invalidates only that last row.
- [ ] Existing indexing, scanning, and Row Cache tests pass, plus a test verifying concurrent reads do not serialize and partial-line append preserves earlier cached rows.
