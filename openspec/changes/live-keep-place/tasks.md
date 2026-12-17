## 1. Spike: nsh keeps the place with keys

- [x] 1.1 (Done by reading nsh-core 0.10.0 and its own tests; see design.md, Spike result.) In a scratch test against the nsh list alone, a keyed list (`key_at`) scrolled to its middle gets 30 rows inserted at 0, then 10,000 rows removed at 0. Check that the first visible key and its offset from the top stay the same.
- [x] 1.2 Same list: remove rows that include the first visible one. Note where the offset rests (D4). If it does not rest at the start, record that `take_in` must scroll to row 0.
- [x] 1.3 Record the result in design.md (D1 holds, or switch to the app-side fallback) before going on.

## 2. Keys in the live build

- [x] 2.1 Give `LiveFile` a `uid` from a counter when it is created. A file changed with Edit… (`swapped`) gets a new one.
- [x] 2.2 Let a built live `Space` carry, per file, its uid and `first`, so that a row's key `(uid, first + line)` is read without the `LiveSpace` lock. A File View (`alone(i)`) keeps its file's uid and `first`.
- [x] 2.3 Unit tests in `held.rs`: a row's key stays the same across a build that merges lines of another file above it, across a trim, and across the removal of an earlier file.

## 3. The Main View list uses the keys

- [x] 3.1 In `grid.rs`, set `.key_at` on the Main View list from the shown `SharedSpace`'s keys when it is live. A Static Log Space sets no keys.
- [x] 3.2 If task 1.2 found that the offset does not rest at the start when the top line left, scroll to row 0 in `take_in` in that case.

## 4. The selection follows its lines

- [x] 4.1 In `take_in`, take the selected row and the Line Selection's rows by `Space::row_key` of the space shown before the build (design D3: not `line_at`/`row_held`).
- [x] 4.2 After `commit`, find them in the new build in one pass (`rows_now`) and set `selected` and the Line Selection in the same `batch`. A line no longer held goes to the oldest line still held. A Line Selection with no line left is cleared.
- [x] 4.3 Do the same for a File View (`part = Some(i)`).

## 5. New rows count

- [x] 5.1 In `take_in`, count as `unseen` only the new lines whose row in the new build is past the last row in view, instead of `len_after - len_before`.

## 6. Tests

- [x] 6.1 New integration test `crates/log_nsh/tests/live_keep_place.rs`, with the fake source and two files. With Follow off, a merge above the view keeps the top line, the selection and the Line Selection on the same lines (spec scenarios "Dòng của file khác chen vào phía trên" and "Dòng đang chọn đứng yên").
- [x] 6.2 Same file: a trim past the Live Window keeps the top line. A top line that left goes to the oldest line held. A selection that left moves to the oldest line held.
- [x] 6.3 Same file: `unseen` grows by the rows below only, and Follow on still stays at the newest row.
- [ ] 6.4 Same file: the File View keeps its top line across a trim. (So far only the unit test checks that a file's own space has the same keys.)
- [x] 6.5 Run only `cargo test --test live_keep_place`, plus `--test live_bookmarks` and `--test live` (the neighbours touched). No `cargo build` and no full suite.

## 7. GUI check

- [ ] 7.1 Run the app with a Live Log Space of several busy files on the local sshd. Scroll up, then watch for a minute through at least one trim: the line in view stays still, and nothing flashes. Also check a drag of the scroll bar while lines arrive, and answer the design's open question about it.
