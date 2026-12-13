# 01: The sideways scroll reaches the end of the longest line

**What to build:** In the Main View and the Focus Pane, the sideways scroll goes to the last character of the widest MESSAGE, however long it is, so every character of every row, and every Search Match painted in it, can be scrolled into view. Today `grid::content_width` caps MESSAGE at `MAX_CHARS` = 4000 characters (`crates/log_nsh/src/grid.rs`); both views use it (`lib.rs` for the Main View, `focus_pane.rs` for the Focus Pane), and the rest of the line is hidden by the cell's `overflow_hidden`.

- Drop `MAX_CHARS` and the `.min(MAX_CHARS)` in `content_width`: the width comes from `Space::widest_message` alone (already found once per space, off the UI thread, from the longest lines of the Line Index).
- Keep the cell text whole: nothing in the row is cut or ends in "…".
- Check that `widest_message` really finds the widest MESSAGE: it reads the 8 longest lines in bytes and counts `text_cells` of their payload, so a line of wide characters (CJK) or tabs that is not among the 8 longest in bytes could be wider. Count tabs as the row draws them.
- Measure before and after with a file that has long lines (lines of 10 KB, 100 KB and 1 MB, e.g. minified JSON), wheel and drag, `cargo bench --bench frame_probe` and `NSH_FPS=1` in the real window (commands in `.scratch/nsh-smooth-scroll/issues/09-frame-time-probe.md` and `11-native-scroll-bar-in-the-main-view.md`). A 1 MB line at 7.3 pt a character is ~7,300,000 pt wide: find out whether nsh lays out and draws a row, its header and the sideways scroll view that wide (macOS, and the Windows Cloud PC on WARP, see `project-cloud-pc-target`). If nsh cannot, write down where it breaks and ask nsh for it. Do not cut the text in the app instead.
- If a long row turns out slow, the cost to look at first is the work around the text, not the text itself: today a row's MESSAGE is copied several times (`ParsedRow.message`, the `text_cell` selection closure in `grid::text_cell`, one `String` per painted piece in `layers::render`), and Syntax Color tokenizes the whole line every time the row is drawn (`file::spans_of`). Ticket these apart if they are needed.

Parent: `.scratch/full-message/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** needs-triage

- [ ] A row whose MESSAGE is longer than 4000 characters can be scrolled sideways to its last character, in the Main View and in the Focus Pane.
- [ ] A Search whose only Match in a row lies past the 4000th character: after Next Match, the Match can be scrolled into view and is painted.
- [ ] No row's text is cut or ends in "…".
- [ ] The Column Header scrolls with the rows to the same end; the room under the last row for the horizontal bar (`grid::hbar_room`) still shows only while the rows are wider than the view.
- [ ] Frame times measured with lines of 10 KB, 100 KB and 1 MB, written in the Comments with the commands run; wheel on ordinary files no slower than in ticket 11's table.

Open question for triage: should Next Match / Previous Match also scroll sideways to the Match when it is off screen (today they move the rows only)?

## Comments

- 2026-12-13: Written after the user ruled out cutting MESSAGE to save render cost: a row must show its line exactly and in full, and a Search Match past a cut would not be seen. The 4000-character cap on the width is that kind of cut.
