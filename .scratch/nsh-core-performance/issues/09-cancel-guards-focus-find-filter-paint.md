# 09: Prevent cancelled Focus Find, Filter, and Highlight Rule scans from overwriting newer results

**What to build:** Typing rapidly in Focus Pane Find or switching Log Spaces while background Filter or Highlight Rule scans are running never flashes stale results or drops valid pending queries. Typing an invalid Focus Find expression leaves any pending valid debounced Find intact instead of silently cancelling it; a cancelled Focus Find scan never overwrites newer or other-space hits; and a cancelled Filter or Highlight Rule scan from a previous Log Space never overwrites the newly opened Log Space's passing rows or row paints.

Parent: `.scratch/nsh-core-performance/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** done (merged into main 2026-12-13)

- [ ] Typing an invalid Focus Pane Find expression does not bump the Find sequence or cancel a pending debounced valid Find; the previous valid query still completes as expected.
- [ ] A Focus Pane Find scan checks both its cancellation flag and current sequence before committing hits, so a superseded or cancelled scan never overwrites `hits` (including across Log Space switches).
- [ ] Background Filter evaluation and Highlight Rule painting check their cancellation flag before writing results to UI state, preventing a slow cancelled task from a previous Log Space from overwriting the current Log Space's results.
- [ ] Automated tests cover invalid-syntax debounce preservation and cancelled-scan non-overwrite for Focus Find, Filter, and Highlight Rules.
