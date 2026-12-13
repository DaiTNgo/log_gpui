# Smooth scroll and large files in log_nsh

A performance review (2026-12-13) of `log_nsh`'s Main View and Focus Pane and of the `log_core` paths they read through. Goal: scrolling holds the display's frame rate (120 fps), a large file opens without a wait, and the app is as fast after it is closed and opened again. Memory and speed come first.

The rows are virtualized and recycled (`virtual_list`), and files are read through the Line Index, so no row text is kept. The cost is in work done around that:

- `log_nsh` has a workspace of its own with no `opt-level`: `cargo run` builds nsh, `log_core` and the app without optimization.
- Opening a Log Space indexes its files (fast, every core), then `Space::count` reads and parses every row again on one thread to count Error / Warn.
- `Space::widest_message` walks the whole Line Index on the UI thread, four times per layout, on every tab change and every Live batch.
- Every row on screen is drawn again when another line is selected, and when a Live batch comes.
- The Index Cache of `log_core` is not used by `log_nsh`: every file is indexed again when the app opens again.
- Go to time parses rows from the start of the file.

Measured (optimized build, 107 MB, 1,010,310 rows, `space::tests::probe_open_of_a_large_file`): Indexing 0.18 s; counting by reading every row 6.8 s; a cold block of 64 rows 0.95 ms.

Not measured: frame times in the real window, and anything on the Windows Cloud PC without a GPU (WARP). Ticket 09.

Tickets are in `issues/`. Tickets 01 to 05 have a patch in the working tree (not committed, made during the review before the tickets were written): keep it or drop it per ticket.
