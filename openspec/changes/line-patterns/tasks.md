## 1. Prerequisites and checks

- [ ] 1.1 Confirm `main-view-scope` is merged (Scope model, Scope section, Scope chip, Undo). If not, build sections 2–5 and 7 first and leave Hide pattern (6.1) and the Scope's Patterns card (6.3) for after it lands. Check how the Scope's store handles an unknown condition kind (design Migration).
- [ ] 1.2 Check how `filter_index` maps (file, line) to view rows across Row Order switches and Live Window trims, and pick where the per-line pattern id lives (design D7, "Rows renumbered").

## 2. Core: shared normalizer and pattern table (`log_core`)

- [ ] 2.1 Move `normalize`, `Normalized`, `BLANK` from `compare.rs` to a new `log_core::pattern` module with a `NORMALIZER_VERSION`; Compare calls it there. `tests/compare_runs.rs` passes unchanged.
- [ ] 2.1a Add the two rules of design D10 (`name=` values, quoted to the closing quote, empty kept; URLs and paths of two segments or more, trailing `.`/`,` outside) with their value ranges; `NORMALIZER_VERSION = 2`. Tests: `user=u41`/`user=u4` equal, `sessionId=null` equal to `sessionId=abc`, `msg="a b" end`, `name= x` kept, `/health` kept, `/api/v1/orders/52` blanked, `see https://x.io/a.` keeps the dot; `words_that_merely_hold_digits_are_not_merged` still passes; a Compare test where two lines differing only by a URL match with the URL yellow.
- [ ] 2.2 Pattern table: 64-bit hash of the normalized text → pattern id; per pattern its `RowSet`, highest level, first line, module/file tallies (≤ 6); cap at 10 000 with an "Other messages" id. Unit tests: same pattern for different numbers/UUIDs/times; `5xx` vs `4xx` differ; empty message; cap.
- [ ] 2.3 Parent Lines only: Continuation Lines take no pattern; lines before the first timestamp get one but are flagged not hideable; a Chunked Record uses the whole record text.
- [ ] 2.4 Per-line pattern ids kept beside the Line Index while Patterns is in use; rebuild the per-pattern `RowSet`s from them on a view rebuild without reading text.
- [ ] 2.5 Counts over a row set: count, share, first/last row, 32-bucket sparkline (by time, or by row position without timestamps), next/previous with rank/select. Tests on a small synthetic Log Space.

## 3. Background counting and Live

- [ ] 3.1 A Scan consumer that normalizes Parent Lines' messages in blocks, nearest-first, progressive, cancellable; started lazily (group first shown, or a pattern condition to apply).
- [ ] 3.2 Live: normalize each batch on the batch worker (ADR-0014) while patterns are kept; remove rows leaving the Live Window; drop empty patterns not named by a condition.
- [ ] 3.3 Recount on Scope/Filter/Search/switch changes on a worker after a 100 ms pause, at most 4 refreshes a second; no text read.
- [ ] 3.4 Measure the first Scan and memory on the largest sample log (GB scale) and a 10M-line synthetic file; record in the change folder.

## 4. Patterns group UI (`log_nsh`)

- [ ] 4.1 Add the Patterns group to the Bottom View: one tab, no `+`, not closable, min width 360, default after Bookmarks; `bottom_view.tsv` group id; an older file without it puts Patterns in the first column after Bookmarks; "Reset Panel Layout" order.
- [ ] 4.2 The list: header (patterns, lines, counting progress, cap notice), columns Count · Level · Pattern · First · Last · When, `∅` chips, one line, sideways scroll, never cut; hover shows the first line as stored.
- [ ] 4.3 Sort by Count / Level / First / Last; Find in patterns field; Main View | Focus switch (kept per Log Space for the run).
- [ ] 4.4 Hidden section "Hidden from the Main View (n)" with Show again.
- [ ] 4.5 Live: keep order while the pointer is over the list, "Re-sort" chip; Pause freezes the list.
- [ ] 4.6 Command Palette "Patterns: Show".

## 5. Navigation

- [ ] 5.1 Selecting a row moves the Main View's current line to the pattern's first counted line; Inspector follows.
- [ ] 5.2 N / ⇧N and ⏎ / ⇧⏎ next/previous with wrap notice and "k of n"; Go to first / Go to last in the row's menu; no narrowing (rule 41).

## 6. Hide and Focus on

- [ ] 6.1 Pattern conditions in the Scope: Hide pattern / Show again, one Undo step, toast, Scope chip count, kept across restarts by text, carried by Saved Scopes; "applying…" until counted.
- [ ] 6.2 Pattern conditions in the Filter: Focus on pattern / Stop focusing, opens a Focus Tab when none is in sight, one Undo step, dropped on restart.
- [ ] 6.3 Patterns card in the Scope and Filter sections listing pattern conditions, removable; Continuation Lines follow their Parent Line.
- [ ] 6.4 Copy pattern and Copy first line in the row's menu.

## 7. New since

- [ ] 7.1 New since field (Go to Time forms, red when unreadable), New badge, Only new; menu: Since this tab was opened (Live), Since the last Break, Since the current line.
- [x] 7.2 Count patterns on the sample logs in `logs/` with the current normalizer and note how many come from words Compare does not blank (input for design Open Question 1). Done: `measurements.md`.

## 8. Docs

- [ ] 8.1 `CONTEXT.md`: add Pattern, Patterns (group), Pattern condition, New since; reword Bottom View (group list), Scope and Filter (pattern conditions), Compare (shared normalizer; its "message with … blanked out" now also names `name=` values and URLs/paths).
- [ ] 8.2 Settle ADR-0042 (status Accepted) once the open questions are answered.
