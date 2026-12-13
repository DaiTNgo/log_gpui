# 01: No test ids in the rows of the app as shipped

**What to build:** A row bound in the app as shipped sends the platform no test id. Ticket `nsh-smooth-scroll/10` kept the Main View's row, gutter and cell ids to test builds (`grid::RowId`, `probe::row_ids`); these were left:

- Each painted Match: `search::painted_spans` names every hit piece `<id>-<k>` and `layers::render` sets it as `test_id` (and the Focus Pane's own painting, `focus_pane.rs` ~933–936, `{id}-hit-k`). With a Search on, every Match on screen is one more mount item per bind. Keep the rounded look; send the id only in test builds.
- The Focus Pane's cells: `fp-<part>-N` and `fp-msg-N` (`focus_pane.rs` ~953–994) are plain `test_id`, not `row_id`.
- Strings made for every row that most rows never use: `format!("hit-{n}-{name}")` for every cell even with no Search (`grid::parsed_row`), `add_id` in `grid::gutter` (used only while the + shows on hover).

Parent: `.scratch/row-draw-cost/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** resolved (branch claude/rdc-01-test-ids-a90ad7)

- [x] In a build without `testing`, a row with Search Matches and a Focus Pane row send no test id (a test through `probe::without_row_ids`, as ticket 10's).
- [x] The UI tests that find hits and Focus Pane cells by id still pass.
- [x] No `format!` per cell or per gutter for an id that is not used.
- [x] `frame_probe` with a Search on, before and after, in the Comments.

## Comments

- 2026-12-13: Done on branch `claude/rdc-01-test-ids-a90ad7` (not merged).
  - `probe::row_ids()` exists in every build and is `false` without `testing`, so the id strings are not made at all in the app as shipped. `grid::RowId` uses it.
  - Matches: `layers::Paint` has a `hit` flag. A hit is rounded whether or not it has an id, so the look is unchanged. `search::painted_marked`/`painted_message` and the Focus Pane's `painted` take the id as a closure, called only in a test build and only when the text has a Match (or a Find hit). No `format!("hit-{n}-{name}")` per cell when there is no Search.
  - Focus Pane: `fp-row-N`, `fp-<part>-N` and `fp-msg-N` go through `row_id`. The `fp-N` string is made only for a row with hits in a test build.
  - `grid::gutter`: the `bm-add-N` / `fp-add-N` id is made inside the hover +, not once per gutter.
  - Inspector and Marks painting: unchanged (`hit` set as before; the Inspector is not a row).
  - New test `tests/shipped_row_ids.rs`. It uses `probe::without_row_ids`, opens the Focus Pane, and runs a Search that matches two rows. It checks that both Main View and Focus Pane Matches are still painted, that no view carries a row id (`row-`, `gutter-`, `cell-`, `msg-`, `fp-row-`, `fp-msg-`, `fp-<part>-`, ...), and that no Match span has an id (`hit-1-0`, `fp-2-hit-0`, ...).
  - Tests run: `cargo test --lib --test shipped_row_ids --test search --test focus_pane --test bookmarks --test inspector`, all pass. Clippy: no new warnings.
  - `bench/frame_probe.rs`: added `LOG_PROBE_SEARCH='<search>'`, which types a Search once the file is open.

  `LOG_PROBE_SEARCH='gateway || orders' cargo bench --bench frame_probe` (1,000,000 rows, ids off). The machine was under heavy load (load average 85–105, three other sessions compiling), so the drag phase and the p99s are noise. Only the wheel medians mean anything:

  | phase | before median / rows med / text med / layout med | after (run 1) | after (run 2) | items/frame |
  |---|---|---|---|---|
  | wheel 3 rows | 1.03 / 0.13 / 0.26 / 0.63 | 0.94 / 0.12 / 0.20 / 0.57 | 0.90 / 0.11 / 0.22 / 0.54 | 20 → 20 |
  | wheel 20 rows | 4.50 / 0.67 / 1.25 / 2.55 | 3.21 / 0.55 / 0.79 / 1.74 | 3.44 / 0.59 / 0.82 / 1.87 | 130 → 130 |
  | drag, new rows | 6.67 / 1.36 / 2.05 / 3.23 | 9.22 (load) | 7.63 (load) | 478 → 478 |

  Found while measuring: a Match's test id is not a mount item of its own. It travels inside the text's attributed string, which is sent on every bind anyway, so the mount items per frame do not change. What goes away is the strings (one per Match, plus one per cell before) and the id ranges in each text's attributed string. The row time per row barely moves (wheel 20: 35.6 → 30.2 / 41.6 µs/row, in the noise). The wheel-20 medians drop ~25%, but the load makes that unreliable. Measure again on a quiet machine to have a firm number.

