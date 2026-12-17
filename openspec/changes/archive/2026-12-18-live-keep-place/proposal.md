## Why

When the user scrolls up in a busy Live Log Space to read, the view does not hold still: it jitters on every tick, and the line being read drifts away. The view keeps its place and its selected row by **row number**, but the rows under those numbers change with each build. In a space of several files, merged by timestamp, a new line of one file often lands above the rows on screen, which pushes every row down. When a file passes its Live Window, about 10,000 of its oldest lines leave at once, which pulls the rows up a long way. Bookmarks already follow their lines through these changes. The place in the view and the selected line do not.

## What Changes

- While Follow is off, a new build of a Live Log Space keeps the line at the top of the view and the selected line where they were on screen. Lines that arrive above the view, or leave the top of the window, no longer move what the user is reading.
- The selected line, and with it the Line Selection, stays on the same log line, not on the same row number.
- If the line at the top of the view left the Live Window, the view goes to the oldest line still held. If the selected line left, the selection moves to the oldest line still held. This is the rule a Focus Tab already follows (L12).
- The same applies to a File View of one file of the space.
- Follow on is unchanged: the view stays at the newest row.
- The count of new rows (`unseen`) counts only rows that came below the line in view, not rows inserted above it.

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities
- `live-log-space`: adds a requirement that, with Follow off, the view and the selected line stay on the same log lines while new lines arrive, merge in above, or leave the Live Window.

## Impact

- `crates/log_nsh/src/live/mod.rs`: `take_in` takes the line at the top of the view and the selected line as `(file, seq)` before `commit`, and puts the view and the selection back on those lines after it. `viewed` also gets the first row in view. The `unseen` count changes.
- `crates/log_nsh/src/live/held.rs`: reuses `LiveSpace::line_at` and `row_held`, which Bookmarks already use. It may need a way to find the oldest line still held.
- `crates/log_nsh/src/grid.rs`: `on_viewable_items_change` passes the first row in view as well as the last.
- `crates/log_nsh/src/state.rs`: `selected` and the Line Selection are set from the anchored line after a live build.
- Tests: a new integration test under `crates/log_nsh/tests/` that uses the fake device source with two files.
- Static Log Spaces and the Bottom View are not affected.
