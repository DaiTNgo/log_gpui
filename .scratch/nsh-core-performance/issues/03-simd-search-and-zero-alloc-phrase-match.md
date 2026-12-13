# 03: SIMD case-insensitive Search and zero-allocation phrase matching

**What to build:** Searching a multi-million-line Log Space, evaluating custom text Filter values, and matching Text Highlights feel near-instant on ASCII logs while remaining fully Unicode-accurate. Case-insensitive needle search uses SIMD byte scanning for ASCII needles without decoding UTF-8 on every byte, boolean phrase evaluation checks whether a line matches without allocating a match-span vector on every matching line, and typing in the Search field reuses the already-compiled query for its input backdrop instead of compiling the query a second time synchronously on every keystroke.

Parent: `.scratch/nsh-core-performance/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** done (merged into main 2026-12-13)

- [ ] Case-insensitive needle search uses a SIMD ASCII fast path that preserves exact boundary semantics around Unicode combining marks and matches existing Unicode behavior on non-ASCII text.
- [ ] Boolean phrase matching during Search evaluation allocates zero heap memory per matching line, and span collection writes directly into a caller-supplied buffer.
- [ ] The Search field backdrop in the UI reuses the compiled query rather than recompiling the search expression or regex a second time per keystroke.
- [ ] Unit tests cover ASCII, mixed-case, combining-mark, and multi-phrase Search correctness, and a 1M-line Search benchmark shows a clear throughput gain.
