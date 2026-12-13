# 04: Parallel Filter & Highlight Rule evaluation, O(1) continuation lookups, and debounced Focus Find

**What to build:** Toggling Filter values, editing Expression Highlight Rules, or typing in Focus Pane Find stays fast and cancellable on large Log Spaces, including logs with long multi-line stack traces. Filter evaluation and Expression Highlight Rule painting run in parallel across CPU cores with work-stealing chunk sizes and cooperative cancellation; continuation lines resolve their parent row in O(1) instead of walking backward quadratically per line, with column keys parsed once per rule rather than per row; and Focus Pane Find debounces rapid keystrokes and cancels in-flight scans when the query changes.

Parent: `.scratch/nsh-core-performance/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** done (merged into main 2026-12-13)

- [ ] Filter evaluation and Expression Highlight Rule painting run in parallel across chunks small enough for Rayon work-stealing, with cooperative cancellation so superseded runs stop promptly.
- [ ] Evaluating text filters or Highlight Rules over multi-line continuation blocks (e.g. a 500-line stack trace) runs in linear time rather than quadratic backward walks, and parses column keys once per predicate rather than once per row.
- [ ] Typing rapidly in Focus Pane Find debounces scans and cancels stale background scans cleanly without queuing overlapping full scans.
- [ ] Filter, Highlight Rule, and Focus Pane Find tests pass, including a regression test on a long continuation block.
