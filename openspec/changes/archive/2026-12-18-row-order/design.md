## Context

The rows of a Log Space are a list of `(file, line)` pairs, `ViewRows`. Every build sorts the lines of all files into that list by timestamp:
- `log_core::space_view::merge_by_meta` and `build_space_view_with_offsets` for a full build;
- `log_nsh::space::Space::appended` for a build that only adds at the end. It returns `None`, which forces a full build, as soon as one new line sorts before the last row.

A Live Log Space (`log_nsh::live::held::LiveSpace`) asks for a build on each tick (`plan` → `prepare` → `commit`). With several files, one file's lines nearly always come in behind another's, so almost every tick is a full build of up to `files × Live Window` lines. The Live Window trim (`keep_window` → `drop_oldest`) and the older lines read by Load more or from a Rotated File (`prepend`) also go through a full build, and they rely on the time merge to place the rows.

`live-keep-place` gave every live row a key `(LiveFile uid, seq)` (`SpaceFile::with_row_key`, `Space::row_key`) and lets nsh anchor the view on it. It still loses the place when lines are inserted densely (nsh `ListDiff::stayed`).

Code that assumes the rows are in time order (found while exploring this change):
- `Space::first_at_or_after_by_index`: Go to time halves over the rows.
- `Space::count`: `stats.first_ms` and `stats.last_ms` are the first and last timed rows; they feed the Go to time range, the "-15m" base and the ruler labels.
- `view_nav::row_gap`: Time Gap.
- The Inspector's Time band, Prev/Module/File (`time_delta.rs`).
- `FilterIndex::anchor_day`, which takes `first_ts`.

These do not depend on row order: Time Range (checked per row), the Δt shown in the status bar and on Bookmarks (min/max), every `partition_point` over row numbers, Focus Tab, and Open in full.

## Goals / Non-Goals

**Goals:**
- In Received, a live build never rebuilds the whole space on a tick: it adds rows at the end or drops them from the front.
- Switching Row Order, live or static, keeps the line being read and the selected line.
- Static Log Spaces can show a Rotation Chain file after file, and the user can choose the order of the files.
- Everything that reads times keeps giving correct answers when the rows are not in time order.

**Non-Goals:**
- Fixing nsh `ListDiff::stayed`. That is a separate ticket and still matters for Time.
- Keeping the arrival order across app restarts. Live lines are not kept either (L10).
- Received for a Static Log Space, or for a Local Live File shown alone. A single file in Received and in Time looks the same, and File View always uses the file's own order.
- Telling apart, in a static file, lines that were written late from lines whose clocks were wrong. A Late Line only says the time went backwards.

## Decisions

### D1. Row Order is a value on the Log Space, read by the build

`RowOrder { Received, Time, File, Auto }` is saved with the Log Space (log-space-persistence), next to the custom file order and the Rotation Chain numbering. A Live Log Space defaults to Received and a Static Log Space to Auto. The build reads it: `Plan` carries it to `prepare`, and `Space::new` gets it for static spaces.

*Rejected*: a single app-wide setting. One user follows a fleet live and reads rotated archives statically, and each needs its own order.

### D2. The arrival sequence lives in `LiveSpace` and is always recorded

`LiveSpace` keeps `arrived: VecDeque<(u64 uid, i64 seq)>`, the same key as `live-keep-place`. Each tick, `pump` appends that tick's new lines, already sorted by their own time (D3). It is recorded in every Row Order, so switching to Received later finds it (spec "Thứ tự nhận được ghi lại"). It costs 16 bytes a line, about 3.2 MB for two files of 100,000 lines.

How the sequence changes:
- **Trim** (`drop_oldest`): drops the entries of that file with `seq < first`. One pass over the deque, done only on a trim, about once per 10% of a Live Window.
- **Prepend** (Load more, an earlier Generation): the new lines go in front as one block, in file order, with the older Generation on top. Their `seq` values are below the file's old `first`, so the keys stay unique.
- **Clear and reread**: the sequence starts again.
- **Edit… swap of a file**: the new `LiveFile` has a new `uid`, so its entries start fresh, and the old uid's entries are dropped.

### D3. A tick in Received is sorted, then appended

`Space::appended` gets a Received mode. It collects the new lines of every file, as it does today, and sorts them by their own time, without the Clock Offset (spec "Clock Offset chỉ ở Time"), then by file order, then by line. Then it appends them, **without** the check that the first new line is not earlier than the last row. A line without its own time stays right after its parent: today such a line returns `None` when there are several files, and in Received it is placed after its parent in the tick's sorted order. If its parent was in an earlier tick, it is appended after that tick's rows and still shows as a Continuation Line under the nearest parent above.

A full build in Received (switching to it, a trim, a prepend, a Log Format change) makes `ViewRows::Merged` from the arrival sequence, mapping each key to `(file index, seq - first)`. It then builds the Filter index with `space_view::space_index`, which already takes a given row list. Nothing has to be sorted.

*Rejected*: ordering by pure arrival within a tick. The pump reads file by file, so one tick would show a block of A followed by a block of B, which is neither readable nor truly the arrival order.

### D4. File and Auto are a different merge in log_core

`space_view` gets `merge_in_file_order(files, order)`, which concatenates the files, and `merge_auto(files, chains)`, which concatenates each Rotation Chain into one lane and then merges the lanes with the existing `Merger`. A Rotation Chain is recognised in log_core by the same name rules as Rotated File (`<name>.<N>`, `-YYYYMMDD`, `-YYYY-MM-DD`, compression suffixes). Those rules already exist for Remote Files and should be reused. Inside a chain, the order comes from the numbering direction saved on the Log Space.

### D5. Late Line comes from a running maximum

The build keeps `max_above: Vec<f64>`: for each row, the greatest own time of the rows above it. An append extends it in O(new rows). A row is a Late Line when its own time is below `max_above[row]` and it is not a Continuation Line. The grid reads `Space::late(row) -> Option<f64>` to draw the muted cell with ↩ and the tooltip. In Time order the vector is not kept, and `late` returns `None`.

### D6. Time readers check whether the rows are in time order

`Space` gets `in_time_order()`, which is true for Time, and for Auto when every lane is in order. When it is false:
- `first_at_or_after` skips the halving and uses `first_at_or_after_by_reading`. It already runs off the UI thread. Reading the rows one by one is fine at 2×100,000.
- `Space::count` keeps the real `min_ms` and `max_ms` for the Go to time range, the "-15m" base, and the ruler labels.
- `view_nav::row_gap` skips Late Lines when it looks for the row above.
- The Inspector's Prev/Module/File keep comparing with the row above and use `signed()`, which already exists.
- `anchor_day` uses the minimum time instead of `first_ts`.

### D7. Switching Row Order keeps the place with the row key

Switching makes a full build in the new order. `take_in` already maps the selection, the Line Selection, and the anchor by `row_key` (`keep_place` from `live-keep-place`). Switching adds one step: the line that was at the top of the view is looked up in the new build, and the view scrolls to it with `scroll_to_index`. This may flash for one frame, which is accepted because the user asked for the switch. A static space has no live key, so its key is `(file index, line)`. `SpaceFile::with_row_key` gets a static form.

### D8. Copy as one file writes text plus a companion

The action writes the held rows in their current order to `<data>/copies/<space>-<YYYYMMDD-HHMMSS>.log`, one source line per row, with Continuation Lines kept. It also writes `<same>.log.sources`: a small header listing the Source Files, then one `u16` file index per row, little-endian. A static open of a `.log` with a matching `.sources` file uses it to fill the Source Column, and opens with Row Order File. Writing happens off the UI thread, with progress in the status bar.

*Rejected*:
- A prefix on each line: it changes the text and breaks Log Formats.
- One file per source: the user asked for one file in the order shown.

### D9. File order and drag

The custom file order is a list of file ids on the Log Space. "Sort files by" gains a "Custom" value, which is set when the user drags. A Rotation Chain is one entry in the drag list. The order is read wherever the file order is used today (sidebar, the tie-break on equal timestamps), and also by File and Auto.

### D10. MCP and naming

- `get_state` adds `row_order` to each Log Space.
- `CONTEXT.md` gets **Row Order** (Received, Time, File, Auto), **Late Line**, **Rotation Chain** and **Copy as one file**. Received is kept apart from **Arrival Time**, which is something else.
- An ADR records that a Live Log Space defaults to Received and explains why: jitter, CPU, and seeing which Device lags.

## Risks / Trade-offs

- **The user may expect a merged timeline because they always had one.** → The Order item is in the Log Space menu, and the first Late Line shown can carry a one-time hint, "Lines are shown as received. Order → By time to merge by time".
- **Late Line noise with clocks that are slightly off.** Two Devices 50 ms apart give many small Late Lines. → Option: a threshold, for example ignore lateness under 100 ms. Open question below.
- **A trim in Received is still a full build.** → It happens once per 10% of a Live Window, as today. If it shows up in measurements, `FilterIndex::drop_rows` (already written, currently unused) can drop rows in place.
- **Tests that assume time order.** `live_keep_place`, `live_clock_offset`, `live_rotated_files`, `timeline_offsets`, and the held.rs unit tests have to set Time, or expect Received. This is where most of the test work goes.
- **Rotation Chain recognition can be wrong** for names such as `app.2024.log`. → Only the listed patterns count, and the user can always choose By time or By file.
- **The companion file can go missing** if the user moves only the `.log`. → The copy still opens, as one file without the original Source Files.

## Open Questions

- Should Late Line have a threshold? Proposed: 0 ms at first, and add a setting if it proves noisy.
- In Time, should Copy as one file also be offered (in time order)? Proposed: yes, with the same action in every Row Order.
- In the Focus Tab, should rows follow the Row Order? Proposed: yes, since it lists rows of the same space in the same order.
