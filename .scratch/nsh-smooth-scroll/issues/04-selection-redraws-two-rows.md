# 04: Selecting a line draws two rows again, not the screen

**What to build:** Holding ↑ / ↓ or clicking lines stays smooth. Today each row's `dynamic` reads `selected` (Main View, `grid.rs`) or `w.selected` and `fp.find_at` (Focus Pane, `focus_pane.rs`), so every row on screen is built, laid out and shaped again for each line chosen.

- A memo per cell (`computed`, which notifies only when its value changes) for "is the current line", "is in a Bookmark" and, in the Focus Pane, "is the Find hit stood on"; the row reads the memos.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** needs-triage

- [ ] Choosing another line builds again only the row left and the row chosen (a counter in a test, or a probe).
- [ ] Selection, Bookmarks, Highlight Rule grounds and Find hits look as before in both views (existing tests pass).

## Comments

- 2026-12-13: A patch is in the working tree (both views). Existing UI tests pass; there is no test yet that counts the rows built.
- 2026-12-13: The patch is kept (user's decision). Not committed yet.
