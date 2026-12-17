## Context

The Main View is an nsh virtual `list` (`grid.rs`, `list(count, row)`), with `.follow_end(px(row_h))` and no row keys. Each live tick, `take_in` (`live/mod.rs`) commits a new `Space` and puts it in `w.file`. The list then sees only a new count. With no keys, nsh treats every change of the count as rows added or removed **at the end**. It keeps its pixel offset, and the rows under that offset are now other lines.

The rows change under the view in two ways:

```
 multi-file merge (every tick)            Live Window trim (every ~10k lines a file)
 ┌──────────────┐  ┌──────────────┐       ┌──────────────┐  ┌──────────────┐
 │ 500 app  812 │  │ 500 wrk  301 │◀new   │ 500 app 812  │  │ 500 app 10812│
 │ 501 app  813 │  │ 501 app  812 │       │ 501 app 813  │  │ 501 app 10813│
 └──────────────┘  └──────────────┘       └──────────────┘  └──────────────┘
   row 500 now shows another line            10,000 rows left above: a jump
```

nsh already has what is needed to fix this. Its `ListState::splice` keeps the visible content in place when rows are inserted or removed above the first visible row, in the same way that a browser anchors its scroll position. It applies only when the list is told about a splice, and it is told only when rows carry keys (`List::key_at`). nsh diffs only the live rows of a `key_at` list, so large lists stay cheap.

Bookmarks already follow their lines across builds by `(file, seq)`, using `LiveSpace::line_at` before the commit and `row_held` after it. The selected row (`selected: Signal<Option<usize>>`) and the Line Selection are still kept by row number.

## Goals / Non-Goals

**Goals:**
- With Follow off, the line at the top of the view stays on screen, in the same place, through merges, trims and Load more, in the Log Space and in a File View.
- The selected line and the Line Selection stay on the same log lines.
- No visible flash: the anchoring happens in the same frame as the new rows.
- The count of new rows counts only rows below the view.

**Non-Goals:**
- Static Log Spaces (their rows do not move) and the Bottom View.
- Smoothing the scroll bar drag (a separate known issue, ticket nss/11).
- A change to Follow on.

## Decisions

### D1. Give the live list row keys, and let nsh anchor the view

The Main View list gets `.key_at(|row| key)` while it shows a Live Log Space. The key is `(file uid, seq)`: an id that never changes for one followed file, and the line's place among every line that file held. nsh then sees a merge as a splice above the view, and a trim as rows removed at 0, and its own `reading_anchor` keeps the visible content in place.

*Alternative: the app anchors the view itself.* It would take the top row as `(file, seq)` before `commit`, then call `scroll_to_index` after it. This needs `first` from `on_viewable_items_change`, and a pixel offset within the row that nsh does not report. It also paints one frame of the new build at the old offset before the scroll, which is the jitter the user reports in a smaller form. It is kept only as the fallback if D1's spike fails (task 1).

### D2. The keys travel with the build

`key_at` runs on the UI thread for live rows, and it must not take the `LiveSpace` lock. So each built live `Space` carries, per file, its uid and `first` (the seq of its first held line), next to the row → `(file, line)` map that `place(row)` already reads. The key is then `(uid[i], first[i] + line)`. `LiveFile` gets a `uid` from a counter when it is created. A file index alone would not be enough: removing a file would shift the index of every file after it, and change all their keys.

A File View (`part = Some(i)`) uses the same key with `i` fixed. A Static Log Space sets no keys, and behaves as it does now.

### D3. The selection follows its lines, the way Bookmarks do

In `take_in`, next to `anchor_bookmarks`, the selected row and the Line Selection's rows are taken as `(file, seq)` with `line_at` before `commit`. After it, they are mapped back with `row_held`, and `selected` and the Line Selection are set inside the same `batch`. If a line is no longer held, the selection moves to the oldest line still held, which is row 0 of the new build (the L12 rule). If every line of a Line Selection is gone, the selection is cleared.

### D4. Rows that left above the view

If the line at the top of the view left the Live Window, nsh's anchor has nothing to hold on to (`reading_anchor` is filtered out, because the anchor row was removed). The view then rests at the start of the list, where the Break says that older lines have left. This matches the spec: "view SHALL tới dòng cũ nhất còn giữ". Task 1 checks this, and if nsh leaves the offset elsewhere, `take_in` scrolls to row 0.

### D5. `unseen` counts rows below the view

Today `grew = len_after - len_before` also counts rows merged in above the view. Instead, `take_in` counts the new lines whose row in the new build is past the last row in view: `lines_since(mark)` mapped with `rows_held`, compared with the last viewable row. `viewed` already tracks the last row in view.

## Risks / Trade-offs

- [nsh's splice anchoring may not reach every case. `follow_end` documents that what is visible stays where it is, but this has not been tested with the large splices at 0 that a trim makes (10,000 rows), or on Windows WARP] → Task 1 is a spike before anything else, with a test on the nsh list alone and a GUI run. The fallback is D1's alternative.
- [`key_at` adds a hash per live row on every build] → Only live rows are read (a sparse diff), and the key is two integers. Check the Perf Monitor while it runs.
- [Our own scroll bar (`bar`) sets the offset while it is dragged. An anchor during a drag can move the content under the thumb by the height of the inserted rows] → Accepted for now. The next mouse move puts the thumb back. See Open Questions.
- [Breaks and Time Gap marks: a Break is part of a row's cell, so a splice with a Break can change the height of a row above the view] → nsh measures rows, and anchoring is based on measured rows, so this is covered. Check it in the GUI run.
- [A file changed with Edit… (`swapped`) keeps its index but is another file] → It gets a new uid, so its old rows go and its new rows come, and the view stays anchored to rows of the other files.

## Migration Plan

UI behaviour only, with no stored data. Rollback means removing `.key_at` from the live list and the selection mapping in `take_in`.

## Open Questions

- Should a drag of the scroll bar hold the anchoring until the mouse is released? This is not in the spec now. Decide after the GUI run.
- Does the Focus Pane's list (Focus Tab) need the same keys? A Focus Tab already handles a current line that left (L12), but its rows can move under a merge as well.
