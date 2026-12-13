# 05: The parsed rows kept cover a screen

**What to build:** Drawing the rows on screen again reads nothing. Today `grid::Cache` keeps one aligned block of 64 parsed rows; a screen lies over two blocks, so a full redraw, or a scroll back and forth over a block edge, reads and converts blocks again (0.95 ms for a cold block).

- Keep the few blocks last used (4), the one last used last.
- Consider the same for the Focus Pane, which reads each row on its own (`parsed(n, 1)` and `raw(n)`).

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** resolved

- [x] A redraw of the rows on screen makes no call to `Space::parsed`.
- [x] Memory: at most 4 blocks of 64 rows per view.

## Comments

- 2026-12-13: A patch is in the working tree for the Main View only. The Focus Pane is not changed.
- 2026-12-13: The patch is kept (user's decision). Not committed yet.
- 2026-12-13: Resolved on `nss/04-05`. Tests: `grid::tests::a_redraw_of_the_rows_on_screen_reads_nothing` (a screen over a block edge reads 2 blocks, drawn again 0 reads, scrolled down and back 1 then 0, never more than 4 blocks of 64 kept, another build of the space read again) and, in the real UI, `tests/row_redraws.rs`: another line chosen reads nothing, and every row on screen of both views drawn again (Search's text changed, its lines kept) makes 0 calls of `Space::parsed` on the UI thread.
  Focus Pane done too (`focus_pane::LinesRead`): it kept no row and read each one twice (`parsed(n, 1)` and `raw(n)`) on every build. Now it keeps up to 256 lines (4 × 64), parsed and as stored, the one last used last, emptied for another space or build. Kept by line, not by aligned block of the space's rows: the pane lists lines that pass a Search, seldom side by side, so a block of 64 rows around each line shown would read 64 rows to show one. On a miss it reads the lines of that row's block of 64 places of the list not kept yet, each run of lines side by side in one `parsed` call (a block of an unfiltered stretch is one call; every third line is 64 calls, as many as before but once). Keyed by line, so a Search, Filter or Find that keeps the lines on screen reads none again. Test: `focus_pane::tests::a_redraw_of_the_pane_reads_nothing`. Memory: up to 256 parsed rows and their text for the pane, as the Main View's 4 blocks. Not measured: time saved in the real window (ticket 09); a Live batch still empties both caches (a new build), ticket 07.
