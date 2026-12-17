## 1. Row Order on the Log Space

- [x] 1.1 Add `RowOrder { Received, Time, File, Auto }` and keep it with the Log Space (log-space-persistence), defaulting to Received for live and Auto for static.
- [x] 1.2 Keep the custom file order (a list of file ids) and the Rotation Chain numbering direction with the Log Space.
- [x] 1.3 Carry the Row Order into the build: `LiveSpace::plan` → `Plan` → `prepare`, and the static `Space::new`.
- [x] 1.4 Unit tests: defaults, saving and loading, and old sessions without the field.

## 2. Arrival sequence (live)

- [x] 2.1 `LiveSpace.arrived: VecDeque<(uid, seq)>`, appended each tick in the tick's sorted order (D3), in every Row Order.
- [x] 2.2 Trim: drop a file's entries below its `first` in `drop_oldest`. Prepend: put Load more and earlier Generations in front as one block, in file order. Clear, reread and Edit… swap start fresh or drop the old uid.
- [x] 2.3 Keep the sequence while the tab is Dormant, and let it go with the last tab.
- [x] 2.4 Unit tests in held.rs: append, trim, prepend, Pause then Resume, and swap.

## 3. Received build

- [x] 3.1 `Space::appended` in Received: sort the tick's new lines by their own time (no Clock Offset), then by file order, then by line, and append them without the time check. A line without a time follows its parent.
- [x] 3.2 Full build in Received: `ViewRows::Merged` from the arrival sequence, with the Filter index from `space_view::space_index`.
- [x] 3.3 Clock Offset and "Times as in the file" are hidden and ignored outside Time, and the saved values are kept.
- [x] 3.4 Unit tests: a lagging Device appends at the end, sorting within a tick, a trim keeps the order, and a Load more block goes on top.

## 4. File and Auto (log_core)

- [x] 4.1 Rotation Chain recognition from file names (reuse the Rotated File name rules), ordered by the numbering direction.
- [x] 4.2 `merge_in_file_order` and `merge_auto` (each chain is one lane, merged with `Merger`), used by `build_space_view_with_offsets`.
- [x] 4.3 Tests in `log_core/tests`: a logrotate chain, reversed numbering, date suffixes, and Auto with one other file.

## 5. Readers of time

- [x] 5.1 `Space::in_time_order()`. `first_at_or_after` reads the rows in order when they are not in time order.
- [x] 5.2 `Space::count` keeps the real min and max for the Go to time range, the "-15m" base and the ruler labels. `anchor_day` uses the minimum.
- [x] 5.3 Late Line: the `max_above` running maximum, extended on append, and `Space::late(row)`.
- [x] 5.4 `view_nav::row_gap` skips Late Lines. Check that the Inspector Time band shows negative values with `signed()`.
- [x] 5.5 Unit tests: Go to time over a Late Line, the min/max span, and Time Gap across a Late Line.

## 6. UI

- [x] 6.1 An "Order" item in the Log Space menu ("As received", "By time", "By file", "Auto"), hidden for a single file, with "Rotated files: Higher number is older / newer" for static spaces.
- [x] 6.2 The TIMESTAMP cell of a Late Line: muted with ↩, and a tooltip "N earlier than the newest line above".
- [ ] 6.3 Switching Row Order keeps the line at the top of the view and the selected line (row key, `scroll_to_index`). Give static rows a key `(file index, line)`.
- [ ] 6.4 Drag to reorder files in the Log Space file list. A Rotation Chain is one block. "Sort files by" shows "Custom".

## 7. Copy as one file

- [x] 7.1 The "Copy as one file" action on a Live Log Space: write the held rows, in the order shown, to `<data>/copies/<space>-<time>.log`, plus `.log.sources`, off the UI thread, with progress shown.
- [x] 7.2 A static open reads `.sources` to fill the Source Column, and opens with Row Order File.
- [x] 7.3 Integration test: two live files, Received, copy, and a Static Log Space with the same order and the right Source Column.

## 8. MCP, docs, tests

- [x] 8.1 `get_state` reports `row_order`.
- [x] 8.2 `CONTEXT.md`: Row Order, Late Line, Rotation Chain, Copy as one file. An ADR on Received as the live default.
- [x] 8.3 Existing tests that assume time order (`live_keep_place`, `live_keep_place_flood`, `live_clock_offset`, `live_rotated_files`, `log_core/tests/timeline_offsets.rs`, and the held.rs and space.rs unit tests): set Time explicitly, or expect Received.
- [ ] 8.4 New integration tests: Received with two files and a lagging one (no rebuild, row keys keep their place); switching Received ⇄ Time keeps the selected line; Static Auto with a chain and one other file; drag order with File.
- [x] 8.5 Rerun `live_keep_place_flood` in Received and check that the line in view stays still at every rate.
- [ ] 8.6 GUI check: several busy live files in Received, a switch to By time and back, a Late Line tooltip, and Copy as one file.
