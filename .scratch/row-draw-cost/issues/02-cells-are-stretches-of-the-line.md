# 02: A row's cells are stretches of its stored line, not copies

**What to build:** Reading a block of rows copies no cell text. Today `file::ParsedRow::of` makes a `String` of TIMESTAMP, LEVEL, MODULE, MESSAGE and every field, though the line is already kept whole and shared in `raw` (`log_core::text::Text`), and `CellsAt` already knows where most cells start in it. `Space::parsed` also clones the file's name into `source` for every row. A cold block of 64 rows takes ~0.95 ms (`nsh-smooth-scroll/10`), and a jump of the bar reads ~3; with long lines (`full-message/01`) MESSAGE is a copy as long as the line, kept twice in each of the 4 blocks of `grid::Cache`.

- A cell whose text is a stretch of `raw` (the `CellsAt` offsets) keeps its range, not a copy; only a cell that is not a stretch (a time made by the reader, a value worked out) keeps its own text.
- `source`: one shared name per file (`Arc<str>`), not a `String` per row.
- The Main View (`grid`), the Focus Pane, the Inspector and whatever else reads `ParsedRow` read through it; no change to what any cell shows.

Parent: `.scratch/row-draw-cost/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** resolved (branch claude/rdc-02-03-no-copies-d0ebe7)

- [x] `ParsedRow` holds no copy of a cell's text that is a stretch of `raw`, and no copy of its file's name.
- [x] Every cell shows exactly what it showed before (existing tests of `ParsedRow` and the views pass; add one with fields and a Log Format whose time is not a stretch of the line).
- [x] A cold block of 64 rows timed before and after (`space::tests::probe_open_of_a_large_file` or `frame_probe`), in the Comments.

## Comments

- 2026-12-13: Done on `claude/rdc-02-03-no-copies-d0ebe7`, commit c82e909. `file::ParsedRow`'s TIMESTAMP, LEVEL, MODULE, MESSAGE and fields are each a `file::Cell`: `Cell::Line { at, len }`, a range into `raw`, or `Cell::Own(Text)` only when the text is not a stretch of the line (an entry's own texts, as `LogEntry::new` makes; an empty cell). `CellsAt` is gone: a cell's place is `Cell::at()`, `None` exactly where `CellsAt` had `None`. Readers go through `time()`, `level()`, `tag()`, `message()` and `field(key)`: the Main View (`grid`), the Focus Pane, `space` (Go to time, counts), Bookmarks, Markers' card labels, the MCP `row_json`, Live. `source` is an `Arc<str>`: one per file (`SpaceFile::source`, made with the file; `SpaceFile::name` stays a `String` so its many readers are unchanged), cloned (a count) per row. No cell shows anything else; a new test, `file::tests::cells_show_their_text_whether_or_not_it_is_in_the_line`, reads a line with a Log Format with a `pid` field (every cell a stretch: a Log Format's time always is one) and an entry whose time `10:00:01` and level are not in its line (kept as its own text; such an entry has no fields), and checks each cell and field against the entry's own texts. Tests run: the lib tests of `file`, `space`, `grid`, `focus_pane`, `mcp`, `live::held`, `marks`, `bookmarks`, `inspector` (78 pass); UI tests `focus_pane`, `inspector`, `cell_selection` pass.
- 2026-12-13: Timed with `cargo test --release --lib space::tests::probe_open_of_a_large_file -- --ignored --nocapture` (1,010,310 rows, 107 MB, lines of ~100 bytes), same machine, same build dir, the old sources checked out for "before": a block of 64 rows read cold before 102.6 / 107.3 / 105.6 / 108.9 µs, after 96.1 / 99.1 / 96.0 µs (about 106 -> 97 µs, -9%). The rest of the read (the line itself, the parse) is unchanged, so the gain grows with the length of a line: MESSAGE was a copy as long as the line. Not timed with long lines nor with `frame_probe`. The ~0.95 ms quoted above (`nsh-smooth-scroll/10`) was measured another way; this probe gives ~0.1 ms on this machine.
