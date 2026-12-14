# Measurements: fewer-views-per-row

Debug build (dev profile), macOS, one run each, 25 s after start (`measure.sh`).
Before = `HEAD` b86cc40 plus the `left_dock.rs` `made_by` fix (worktree `../log_gpui_base`);
after = this change. "Real config" = the user's own config folder (a Log Space open);
"empty config" = `LOG_NSH_CONFIG_DIR` on an empty folder. Raw output: `measure-<before|after>-<real|empty>.txt`.

## Footprint at start (task 1.2 and 5.1)

| | Before | After | Change |
|---|---|---|---|
| Real config: physical footprint | 131.7 MB | 115.3 MB | −16.4 MB (−12 %) |
| Real config: CoreAnimation (dirty) | 20.5 MB, 233 regions | 3.8 MB, 107 regions | −16.7 MB |
| Real config: IOSurface (dirty) | 13.7 MB | 17.2 MB | +3.5 MB |
| Empty config: physical footprint | 32.5 MB | 32.9 MB | +0.4 MB (noise) |

Reading: nearly all the saving is CoreAnimation, the per-view layers the rows needed. IOSurface
went up a little (window size and what was on screen can differ between runs; one run each, so
differences of a few MB are inside the noise). The empty config is unchanged, as expected: no rows.
The 142 MB in the proposal was a different run of the same kind; this machine and run gave 132 MB before.

## Frame time (`cargo bench --bench frame_probe`, headless, 1,000,000 rows, optimized)

Medians of the engine thread per frame, ms. Run twice each, interleaved (before, after, before,
after); raw output `probe-<before|after>-<1|2>.txt`. The machine was busy with other sessions'
builds (load 8 before the first run, 25-45 in the others), so the runs differ a lot from each other.

| phase | before 1 | before 2 | after 1 | after 2 |
|---|---|---|---|---|
| wheel 3 rows | 0.44 | 0.63 | 0.39 | 0.98 |
| wheel 20 rows | 2.62 | 2.75 | 1.55 | 2.32 |
| drag the bar, new rows | 7.41 | 5.35 | 6.75 | 4.91 |
| wheel back | 0.54 | 0.92 | 0.89 | 1.02 |
| wheel 20 rows, p99 | 8.36 | 6.16 | 4.23 | 6.56 |

Reading: no frame time got worse that the run-to-run spread cannot explain, and "wheel 20 rows"
(the phase that builds the most rows per frame) is lower in both "after" runs (1.55 and 2.32 against
2.62 and 2.75). The spread between two runs of the same build (e.g. wheel 3 rows 0.44 and 0.63) is as big
as most differences, so this is "no regression, a hint of a gain", not a measured gain. A quiet machine
would be needed to say more.

## Appearance, before and after (task 5.2): a headless dump, not screenshots

A temporary test (since deleted) opened the same four-line Log Space on both builds and dumped, for
six states (plain, current line on a Marker row, current line on a plain row, a line picked in the
Gutter, the pointer on a Gutter, the Focus Tab with a Search), every view with a test id (bounds and
background) and every text (its string, its runs' colours and weights, the box it is drawn in).

- Every view with a test id has the same x, width and background in all six states (97 to 161 views each).
- Every text has the same string, runs, position and height. Only differences: the TIMESTAMP text's box is
  1 pt wider (it no longer has its own right border; the text starts at the same x), the Marker triangle's
  box is 8 wide, centred, instead of 4 wide in an 8-wide view (its glyph should land on the same pixel),
  and a text background's internal node id.
- The cells are 14 pt tall instead of 22 (no wrapper), their text at the same y.
- TIMESTAMP's rule is at x 521 to 522, where the old border was (cell right edge 522 less 1 pt).
  It first ran the whole height of the grid, past the last row; it is now as tall as the rows
  (88 pt for four rows of 22), as the old borders were. (On a Live Space with a Break above the rows
  it ends about a Break's height early on a short file.)

Not covered: pixels (a screenshot at 2× or 1× would show the triangle's centring and any 1 px
rounding), Time Gap, Break, Highlight Rule, Search Match, Bookmark and Continuation Line rows.

## Not measured yet

- Views per row (counted by `tests/row_views.rs`: a plain row is a Gutter of 2 views plus one view
  per cell; before, each cell was 2 views and the Gutter had a third, empty Marker view).
