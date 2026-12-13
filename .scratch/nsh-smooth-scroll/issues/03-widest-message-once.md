# 03: The widest MESSAGE is found once per Log Space

**What to build:** A tab change or a Live batch does not walk the Line Index on the UI thread. Today `grid::content_width` calls `Space::widest_message`, which decodes every line length of every file (`longest_lines_from(0, 8)`), then scans the merged rows for each of the 8 lines (`row_of`, a scan in a Log Space of several files), then reads them. It runs in four bindings (Main View width, Focus Pane width, and `hbar_room` of each), each time `file` or the column widths change: so on every Live batch, up to 10 a second.

- Find it when the space is made (off the UI thread) and keep it.
- For appended rows, look only at the new lines.
- Read the line from its file directly: no `row_of`.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** resolved

- [x] `widest_message` reads nothing when called.
- [x] A longer line appended to a Live Log Space widens the view.
- [x] The sideways scroll of a Static Log Space is as wide as before.

## Comments

- 2026-12-13: A patch is in the working tree: field `Space::widest`, test `the_widest_message_is_kept_and_grows_with_new_lines`.
- 2026-12-13: The patch is kept (user's decision). Not committed yet.
- 2026-12-13: Committed on `nss/01-03`. Tests added in `crates/log_nsh/src/space.rs`: `the_widest_message_is_kept_and_grows_with_new_lines` now reads through a source that counts the bytes read and asserts `widest_message` reads none (before and after a Live append), and that the appended longer line widens it; `a_static_space_scrolls_as_wide_as_its_widest_message_read` checks, for one file, two merged files and wide (CJK) cells, that the kept width equals the widest MESSAGE of every row read. The width now comes from the Line Index entry's payload, not the parsed row's MESSAGE: `a_log_space_of_several_files_reads_them_with_its_own_format` now also asserts they give the same width for Log Formats of their own (one file, two files under another file's format, Auto-detect). Not verified: the real window.
