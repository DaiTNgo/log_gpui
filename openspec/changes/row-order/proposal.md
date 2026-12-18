## Why

A Live Log Space with several files is merged by timestamp. Whenever one file's lines arrive later than another's, which happens on almost every tick, they land among the rows already shown. The whole space is then built again, and the rows on screen move. `live-keep-place` holds the line being read in most cases. At high rates, though, nsh still loses the place, and the rebuild costs CPU on every tick. Users following several Devices also want to see lines in the order they came, the way `tail -f` and logcat show them, so they can tell which Device is lagging. Static Log Spaces have the opposite problem: a set of rotated files (`app.log.2`, `app.log.1`, `app.log`) is already in order, file after file, so merging it by time adds nothing.

## What Changes

- **Row Order**, a new setting on each Log Space, decides how its rows are ordered:
  - **Received** (live only): lines in the order the app got them.
  - **Time**: merged by timestamp, as today.
  - **File**: one file after another, each in its own line order.
  - **Auto** (static only): each Rotation Chain in File order, merged by Time with the other files.
- A Live Log Space starts in **Received**. Turning on **By time** gives today's merged timeline. Clock Offset shows, and applies, only in Time.
- In Received, the lines of one tick are sorted by their own time and then added at the end. A build only adds rows at the end or drops them from the front, so it is never a full rebuild.
- The app records the order lines arrived in, even in Time, so the user can switch back and forth without losing it. Switching keeps the line being read and the selected line.
- Load more and an earlier Generation go on top as one block, in file order.
- Pause keeps the order. A new **Copy as one file** action writes every line held in the Live Window, in the order shown, to one file. A hidden companion file records which Source File each line came from, so the copy keeps its Source Column.
- A **Late Line** is a line whose time is earlier than the newest time of the ticks before it. Its TIMESTAMP cell is muted with ↩, and a tooltip says how late it is. Late Lines show in any Row Order that is not Time.
- When the rows are not in time order:
  - Time Gap skips Late Lines.
  - The Inspector's Time band shows negative values.
  - Go to time goes to the first row from the top whose time is at or after the target.
  - The first and last time of the space become its real minimum and maximum.
- **Rotation Chain**: files of a Static Log Space whose names mark them as rotations of one file (`<name>.<N>`, `.gz` and similar, date suffixes). By default the highest number is the oldest, as in logrotate. The direction of the numbering can be set per Log Space.
- The files of a Log Space can be dragged into a new order. A Rotation Chain moves as one block. The order decides File order, which of two lines with the same time comes first, and the order files are listed in everywhere.
- The Row Order chosen is kept with the Log Space across restarts. The arrival order lasts while a tab is Dormant and goes when the last tab of the space closes.
- MCP `state` reports the Row Order.

## Capabilities

### New Capabilities
- `row-order`: the Row Order setting and its values, the defaults for live and static, Received ordering by tick, switching while reading, Late Lines, Rotation Chains, and how Time Gap, the Inspector, Go to time and the time span behave when rows are not in time order.

### Modified Capabilities
- `merged-timeline`: "merged by timestamp" applies only when the Row Order is Time, and "a new line goes to its place by timestamp" only in Time.
- `log-space`: the files of a Log Space can be dragged into order, a Rotation Chain moves as one block, and that order is used for File order.
- `live-log-space`: in Received, Load more and earlier Generations go on top as one block. Copy as one file is added. Clock Offset applies only in Time.
- `time-gap-mark`: a Late Line has no Time Gap mark and is not counted as the row before the next mark.
- `mcp-server`: `state` reports the Row Order of the space.

## Impact

- `crates/log_nsh/src/live/held.rs`:
  - records the arrival sequence `(uid, seq)` per Live Log Space, trimmed with the Live Window;
  - builds by appending in Received;
  - places prepended blocks on top.
- `crates/log_nsh/src/space.rs`:
  - an append path that skips the time check;
  - row order taken from a given sequence;
  - `first_at_or_after` reads rows in order when they are not in time order;
  - `Space::count` uses min/max.
- `crates/log_core/src/space_view.rs`: File and Auto order alongside `merge_by_meta`, and Rotation Chain recognition for static files.
- `crates/log_nsh/src/view_nav.rs` (Time Gap) and `crates/log_nsh/src/time_delta.rs` (Inspector): Late Line rules.
- Log Space menu and file list: the Order item, drag to reorder, and the Rotation Chain numbering setting.
- Log Space persistence: Row Order, file order, and numbering direction.
- Copy as one file: writes the file and its companion. Static read of the companion feeds the Source Column.
- MCP `state`.
- `CONTEXT.md`: Row Order, Late Line, Rotation Chain, Copy as one file. An ADR for Received as the live default.
- Tests:
  - live tests that assert time order (`live_keep_place`, `live_clock_offset`, `live_rotated_files`, the held.rs unit tests) need Time set explicitly, or new expectations for Received;
  - new tests for Received, switching, Late Line, Copy as one file, Auto with a Rotation Chain, and drag order.
- Depends on `live-keep-place`, which keeps the place by row key. Row Order builds on its keys.
