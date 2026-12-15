# 06: Search and Focus Find share their logic

Status: resolved

**What to build:** Search (`search.rs`) and Focus Find (`focus_pane.rs`) do the same work over different rows (all rows of the Log Space vs. the lines the Focus Tab lists). Share the logic, so the two cannot drift, and close the gaps where they already did.

## Duplicated (code, 2026-12-15)

| Work | Search | Focus Find |
|---|---|---|
| Compile, wrong text keeps the last valid one | `search::start` | `find_hits` + `next_find_step` |
| Wait for a pause, then scan off the UI thread; a newer one stops the older | `PAUSE` 100 ms, `runs.search` (`Latest`), `scan` (par `filter_range` in blocks) | `FIND_PAUSE` 100 ms, `find_run` (`Latest`), `find_in` (par `filter_parts`) |
| Next / previous with wrap-around | `search::step` over a `RowSet` | `find_step` over a `Vec<usize>`: same index arithmetic |
| "2 of 5" / "5 matches" / "No matches" | `search::position` | `count_text` ("3 of 41", "41 finds") |
| ↑ ↓ Enter in the field | window key bindings while focused (`search::install`) | the input's `on_key_press` + `on_submit` |

## Gaps the duplication already made

- **⇧Enter in Focus Find** only writes the history entry (`search::install`); it does not go to the previous find, as it does in Search.
- **No "Searching…"** in Focus Find: Search shows it while its scan is pending; the Find count keeps the old number.

## Shape (suggestion)

- `search::Scanner` (or a free function) taking: the text + Regex signals, the rows to scan (`All` / a listed `Arc<Vec<usize>>`), a `Latest`, the pause; writing `{compiled, rows, pending, bad}`. Search adds its ruler `marks` on top.
- `search::wrap_step(len, partition_point, from, forward) -> Option<usize>` used by `step` and `find_step`.
- `search::position_text(at, len, nouns)` behind both counts (keeping Focus Find's "N lines" / "N of M lines" for the Find Filter case).
- The ↑ ↓ ⇧Enter keys bound one way for both fields.

## Acceptance

- [x] One debounced, cancellable scan used by both; `next_find_step`'s rules (and its tests) hold for Search too
- [x] One wrap-around step function
- [x] ⇧Enter in Focus Find goes to the previous find
- [x] Focus Find's count says it is still looking, as Search does
- [x] Existing Search and Focus Find tests pass unchanged

## Answer

`search::Scanner`, `wrap_step` and `position_text` serve Search and Focus Find; ⇧Enter in Focus Find goes to the previous find and the count says "Searching…" while pending (commit 21919622). A Focus Find with no finds now reads "No finds". Tests and the running app checked by the owner 2026-12-15.
