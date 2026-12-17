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

### D3. The selection follows its lines by the same key

`take_in` calls `keep_place(before, now)` with the space shown before the build and the one shown after it (the whole Log Space, or the file's own space in a File View). It skips everything when both spaces share a `lineage`: an appended build holds the same rows at the same places. Otherwise it reads the `row_key` of the selected row, of the Line Selection's rows, of where a Shift-click starts, of the row with selected text, and of the first and last rows in view. Then it finds their rows in the new build in one pass over its rows. It does not use `line_at`/`row_held`: on a merged space, `row_held` scans the rows once for each line, which is too slow for a large Line Selection on every tick. The new values are set inside the same `batch` as `w.file`.

- A selected line that is no longer held goes to the oldest line held, which is row 0 (the L12 rule).
- A Line Selection loses its lines that left, and is cleared when none is left.
- Selected text whose row left is cleared.

### D4. Rows that left above the view

When rows move under the view, nsh anchors on the first visible row that stayed. When any line in view left the Live Window, `keep_place` scrolls to the start of the list (`scroll_to_offset(0)`): the oldest line held, under the Break that says older lines have left. A file loses its oldest lines first, so a line in view that left means the part being read is going. The first row nsh reports is often one that the viewport's top edge cuts through. Checking only that row missed the case: nsh then anchored a lower row and left the view one row short of the start. `viewed` keeps the first and last rows in view in `Live::view_rows`, read untracked.

### D5. `unseen` counts rows below the view

An appended build adds only below the view, so it still counts `len_after - len_before`. A build made again counts the rows below the last line in view after the build, minus those below it before. If that line left, it counts `len_after - len_before`.

## Spike result (task 1)

Read in nsh-core 0.10.0 and checked against its own tests:
- `ListState::splice` and `reorder_sparse` keep the first visible row that stayed in place (`reading_anchor` / `reorder_anchor`). The test `splices_keep_measurements_cells_and_the_visible_content` covers rows inserted above.
- For more than 4096 rows, `key_at` lists are diffed by `diff_indexed_live`. It reads the old key of each live cell, then looks for it in the new rows: at the same index, shifted by the change in count, or else within ±256 rows (`INDEXED_WINDOW_PAD`) of the old span and of the shifted span.
- `anchor_end` measures the distance to the end after subtracting the scroll that keeping rows in place made, so a list at its end stays there when 10,000 rows leave at its start.
- When no visible row stayed, there is no anchor and the pixel offset stays.

So D1 holds. The ±256 window gives the limit listed under Risks.

## Flood measurement (tests/live_keep_place_flood.rs)

Two files, each going forward in time, with worker.log behind app.log. The view is 40 rows above the newest row, the Live Window is 3,000 lines a file, and there are 10 ticks per rate. Rates are lines per tick per file. Without `key_at`, the line in view is pushed out of sight on the first tick at every rate.

| case | 20 | 100 | 250 | 500 | 1000 | 2500 |
|---|---|---|---|---|---|---|
| near end (worker 1.5 s behind) | still | still | moves once by 4 rows, then holds | moves | moves | moves |
| above view (worker far behind) | still | still | still | moves | moves | moves |

The cause is in nsh-core 0.10.0, `ListDiff::stayed`. A row in the changed middle of a diff counts as having stayed only if one of its old neighbours is still directly beside it. When the lines of the file that runs behind land between nearly every pair of rows in view, the line at the top has new rows on both sides and is taken for one that moved. `reorder_anchor` then anchors the first lower row that passes the test, and the line at the top moves by the number of rows inserted between the two. A diff of a live build has no moved rows, only rows inserted and removed in order. So if nsh treated every paired row as staying when a diff moves nothing, this case would be fixed. That fix belongs in nsh.

## GUI run (task 7.1, 2026-12-18, macOS, local sshd)

Four files of one Device, 40 lines a second each, three of them 1 s, 2 s and 5 s behind the newest so that their lines merge above the view. Live Window 1,500 lines a file, so every file trims every tick after about 40 s. Window captured every ~3 s and read by OCR.

Seen in the frames:
- **Merge above the view:** the line at the top kept its y while its row number went 260 → 285 → 372 over three captures.
- **Trims:** between two captures 14 s apart (several trims, 2,600 rows left above) the same lines stayed at the same y, with the same timestamps; the selected row went 4571 → 1971 and stayed in place.
- **Selection:** it kept its line through merges and trims.
- **Sources popup and "as in file" switch** (rebuilds the space) were used in the same run; no problem seen.

Not visible in still frames: a one-frame flash, and the scroll bar drag. The frames show a drag happened (thumb mid-list, then the list at row 1 under the Breaks) with no sign of trouble. The user, who watched the run, accepted both ("all OK"), with no detail given. So the open question about holding the anchor during a drag is closed for now: no change to the spec; reopen it if a jump under the thumb is reported.

One thing to know: "Follow ↓ N new" reached 10,972 while the space held 6,324 rows. It counts every line that came below the line at the top since Follow went off, including lines of other files that were trimmed later, so it can pass the number of rows held. It is not wrong by D5, but it is not "rows below the view" either.

## Risks / Trade-offs

- [Dense interleaving: past about 100 lines a tick per file, the line at the top can move by a few rows on a build (see the measurement above)] → Fix it in nsh (`ListDiff::stayed`, for a diff with no moved rows), or work around it in the app. Not done yet.

- [In a list of more than 4096 rows, nsh finds where a live row went only within ±256 rows of its old span, or of that span shifted by the change in count. A build where more than ~256 rows are merged in above the view, or one that trims and also adds more than ~256 rows below the view, finds no match and does not anchor. The view then jumps, as it does today] → A tick is 150 ms, so this takes more than ~1,700 lines a second merged above the line in view. If it shows in the GUI run, the fallback is to scroll to the anchored row from `keep_place` when the list did not hold it.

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
