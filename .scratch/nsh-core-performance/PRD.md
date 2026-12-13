# Core and Native Shell Performance

A follow-up performance review (2026-12-13) of `log_core` and `log_nsh` after the `nsh-smooth-scroll` work landed. Main View virtualization, row-selection redraw isolation, multi-block row caching, Line Index counting, Index Cache persistence, and binary-search Go to Time are in place.

What remains falls into three areas:

- **Core I/O, indexing, Search, and Filter (`log_core`):** disk reads serialize behind a single file-handle lock, cold-block reads hold the index lock across I/O and take per-row metadata locks, Row Cache eviction sorts the whole shard under a lock, line parsing and column chunk indexing allocate heavily per line, Search scans ASCII byte-by-byte without SIMD and allocates on every matching line, and Filter evaluation runs single-threaded with quadratic continuation walks.
- **Remote streaming and Archives (`log_core`):** remote streams use unbounded channels, compressed remote reads parse every line's timestamp even without a time range, Remote Command resume deduplication and backward backfill do quadratic work, and Archive Cache unpacking `fsync`s every extracted file.
- **Remaining UI-thread work (`log_nsh`):** Text Highlight painting recompiles its matcher and reads uncached raw text on every visible row, span layering is quadratic and allocates even when no layers are active, Live Log Space pumping and window trimming still run on the UI thread every tick, Focus Pane Find lacks debounce and cancellation, and Bookmarks, Terminal output, and exports are unvirtualized or synchronous.

Tickets live in `issues/`, ordered so blocking dependencies come first.
