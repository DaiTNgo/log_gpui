# 05: The parsed rows kept cover a screen

**What to build:** Drawing the rows on screen again reads nothing. Today `grid::Cache` keeps one aligned block of 64 parsed rows; a screen lies over two blocks, so a full redraw, or a scroll back and forth over a block edge, reads and converts blocks again (0.95 ms for a cold block).

- Keep the few blocks last used (4), the one last used last.
- Consider the same for the Focus Pane, which reads each row on its own (`parsed(n, 1)` and `raw(n)`).

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** needs-triage

- [ ] A redraw of the rows on screen makes no call to `Space::parsed`.
- [ ] Memory: at most 4 blocks of 64 rows per view.

## Comments

- 2026-12-13: A patch is in the working tree for the Main View only. The Focus Pane is not changed.
- 2026-12-13: The patch is kept (user's decision). Not committed yet.
