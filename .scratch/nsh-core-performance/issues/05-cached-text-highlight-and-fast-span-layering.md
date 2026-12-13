# 05: Cached Text Highlight matcher and fast span layering for visible rows

**What to build:** Scrolling Main View and Focus Pane stays smooth even when Text Highlights, Markers, Search highlights, and Syntax Color are all active at once. The Text Highlight matcher is compiled once when highlights or their enabled toggles change rather than once per visible row per frame, Markers look up by space and row in O(1), visible rows do not perform extra uncached disk reads to fetch raw line text for highlighting, and cell span layering takes a zero-allocation fast path when no highlight layers apply and uses an O(S) sweep-line instead of O(S²) scans when multiple layers overlap.

Parent: `.scratch/nsh-core-performance/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** done (merged into main 2026-12-13)

- [ ] Text Highlight matching reuses a memoized compiled matcher invalidated only when highlights or enabled state change, and Marker lookup for a row is O(1) rather than a linear scan.
- [ ] Rendering visible rows with Text Highlights or Markers active does not perform uncached per-row disk reads.
- [ ] Span layering skips intermediate vector allocations when all layers are empty, merges active layers in linear time (sweep-line), and keeps overlapping highlight precedence identical to existing behavior.
- [ ] Text Highlight, Marker, and span-layering tests pass, and `frame_probe` shows lower per-row build cost.
