# 04: Selecting a line draws two rows again, not the screen

**What to build:** Holding ↑ / ↓ or clicking lines stays smooth. Today each row's `dynamic` reads `selected` (Main View, `grid.rs`) or `w.selected` and `fp.find_at` (Focus Pane, `focus_pane.rs`), so every row on screen is built, laid out and shaped again for each line chosen.

- A memo per cell (`computed`, which notifies only when its value changes) for "is the current line", "is in a Bookmark" and, in the Focus Pane, "is the Find hit stood on"; the row reads the memos.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** resolved

- [x] Choosing another line builds again only the row left and the row chosen (a counter in a test, or a probe).
- [x] Selection, Bookmarks, Highlight Rule grounds and Find hits look as before in both views (existing tests pass).

## Comments

- 2026-12-13: A patch is in the working tree (both views). Existing UI tests pass; there is no test yet that counts the rows built.
- 2026-12-13: The patch is kept (user's decision). Not committed yet.
- 2026-12-13: Resolved on `nss/04-05`. A probe, `log_nsh::probe` (built for tests only, `testing` feature; nothing in the app), records the rows each view builds and the calls of `Space::parsed`, on the threads that draw rows. `tests/row_redraws.rs` (80 lines, Focus Pane listing all of them): a line chosen in the Main View, then another, builds again exactly rows {55, 60} of the Main View and reads nothing; in the Focus Pane, line 66 then 67 chosen there builds exactly rows {65, 66} of the pane. Not counted: the other view in each case, because it scrolls to the line chosen (the pane to the view's line at 30 %, the view to the pane's), and rows coming in sight are built as for any scroll. Existing UI tests pass: focus_pane, bookmarks, bookmark_lists, filter_highlights, search, main_view_scroll, live, live_bookmarks, smoke. Not checked: the frame time in the real window (ticket 09).
