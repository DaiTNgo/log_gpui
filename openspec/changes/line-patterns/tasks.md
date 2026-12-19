## 1. Prerequisites and checks

- [ ] 1.1 Check how far `main-view-scope` (ADR-0040, accepted) is built: Scope applied at read, Scope section, chip, Undo, persistence of Scope and Filter. If not built, build sections 2–5 and 7 first and leave Hide pattern (6.1) and the Scope's Patterns card (6.3) for after it lands. Check how the Scope's store handles an unknown condition kind (design Migration).
- [ ] 1.2 Check how `filter_index` maps (file, line) to view rows across Row Order switches and Live Window trims, and pick where the per-line pattern id lives (design D7, "Rows renumbered").

## 2. Core: shared normalizer and pattern table (`log_core`)

- [ ] 2.1 Masking in a new `log_core::pattern` module: `compare::normalize` as it is, then `name=` values (quoted to the closing quote, empty kept) and URLs/paths of two segments or more (trailing `.`/`,` outside), keeping each masked value's byte range. Compare's code and `tests/compare_runs.rs` unchanged. Tests: `user=u41`/`user=u4` equal, `msg="a b" end`, `name= x` kept, `/health` kept, `/api/v1/orders/52` masked, `see https://x.io/a.` keeps the dot.
- [ ] 2.2 Drain tree: tokenize on whitespace; route by token count then first token (`∅`/digit first token to a wildcard branch, ≤ 100 children); similarity = equal constant tokens ÷ count (a template wildcard does not count); join at ≥ 0.5, else new template; differing positions become wildcards; cap at 10 000 with an "Other messages" id; per pattern its `RowSet`, highest level, first line, module/file tallies (≤ 6). Tests: the spec's scenarios (bob/alice joined, `login ok for bob` / `login failed: quota exceeded` apart, different token counts apart, same result for the same lines whatever the Row Order), empty message, cap.
- [x] 2.3 **Measure before accepting the design:** run masking + Drain on the samples of `measurements.md` and on `big-5m.log` for thresholds 0.4 / 0.5 / 0.6 and routing by 1 or 2 first tokens; record patterns per log, a sample of merged words, and lines per second of one consumer. Pick the constants; if one consumer is too slow, switch to one tree per block merged (design Open Question 10). Done: `measurements.md` → wildcards not counted as equal, routing by the first token, threshold 0.5, one tree.
- [ ] 2.3a Template matching for pattern conditions (same token count, constant tokens equal, wildcard takes any); fast path: clusters equal to or narrower than the condition taken whole, wider ones checked line by line in the background. Tests: the spec's "Mẫu tổng quát hơn sau khi ẩn".
- [ ] 2.3b Values behind a wildcard: for one pattern, read up to 100 000 of its counted lines in the background, tally each wildcard's original text (masked value or token), top 10 with counts and share. Tests: `connection ∅ by peer` with closed ×12 / reset ×3.
- [ ] 2.3c Parent Lines only: Continuation Lines take no pattern; lines before the first timestamp get one but are flagged not hideable; a Chunked Record uses the whole record text.
- [ ] 2.4 Per-line pattern ids kept beside the Line Index while Patterns is in use; rebuild the per-pattern `RowSet`s from them on a view rebuild without reading text.
- [ ] 2.5 Counts over a row set: count, share, first/last row, 32-bucket sparkline (by time, or by row position without timestamps), next/previous with rank/select. Tests on a small synthetic Log Space.

## 3. Background counting and Live

- [ ] 3.1 A Scan that masks and tokenizes Parent Lines' messages in parallel blocks and feeds one Drain consumer in file order (Log Space file order, each file in line order), progressive, cancellable; started lazily (group first shown, or a pattern condition to apply).
- [ ] 3.2 Live: mask and tokenize each batch on the batch worker (ADR-0014) and feed Drain in the order received while patterns are kept; templates may grow more general; remove rows leaving the Live Window; drop empty patterns not named by a condition.
- [ ] 3.3 Recount on Scope/Filter/Search/switch changes on a worker after a 100 ms pause, at most 4 refreshes a second; no text read.
- [ ] 3.4 Measure the first Scan and memory on the largest sample log (GB scale) and a 10M-line synthetic file; record in the change folder.

## 4. Patterns group UI (`log_nsh`)

- [ ] 4.1 Add the Patterns group to the Bottom View: one tab, no `+`, not closable, min width 360, default after Bookmarks; `bottom_view.tsv` group id; an older file without it puts Patterns in the first column after Bookmarks; "Reset Panel Layout" order.
- [ ] 4.2 The list: header (patterns, lines, counting progress, cap notice), columns Count · Level · Pattern · First · Last · When, the template with `∅` chips, one line, sideways scroll, never cut; hover shows the first line as stored.
- [ ] 4.2a Values list under a row: opened from a `∅` chip or Show values; top 10 per wildcard with count and share, "+n more values", "from the first 100 000 of N lines"; a value's menu: Focus on this value, Copy value.
- [ ] 4.3 Sort by Count / Level / First / Last; Find in patterns field; Main View | Focus switch (kept per Log Space for the run).
- [ ] 4.4 Hidden section "Hidden by the Scope (n)": the Scope's pattern conditions with Show again, no counts (their lines are not kept, ADR-0040).
- [ ] 4.5 Live: keep order while the pointer is over the list, "Re-sort" chip; Pause freezes the list.
- [ ] 4.6 Command Palette "Patterns: Show".

## 5. Navigation

- [ ] 5.1 Selecting a row moves the Main View's current line to the pattern's first counted line; Inspector follows.
- [ ] 5.2 N / ⇧N and ⏎ / ⇧⏎ next/previous with wrap notice and "k of n"; Go to first / Go to last in the row's menu; no narrowing (rule 41).

## 6. Hide and Focus on

- [ ] 6.1 Pattern conditions in the Scope: Hide pattern / Show again, one Undo step, toast, Scope chip count, tested at read time by masking + template match (lines dropped, ADR-0040), kept across restarts as a template, carried by Saved Scopes; hidden section "Hidden by the Scope" without counts.
- [ ] 6.2 Pattern conditions in the Filter: Focus on pattern / Stop focusing and Focus on this value (the template with that wildcard made constant), opens a Focus Tab when none is in sight, one Undo step, kept across restarts with the Filter (ADR-0040).
- [ ] 6.3 Patterns card in the Scope and Filter sections listing pattern conditions, removable; Continuation Lines follow their Parent Line.
- [ ] 6.4 Copy pattern and Copy first line in the row's menu.

## 7. New since

- [ ] 7.1 New since field (Go to Time forms, red when unreadable), New badge, Only new; menu: Since this tab was opened (Live), Since the last Break, Since the current line.
- [x] 7.2 Count patterns on the sample logs with Compare's normalizer and extra masking rules (input for design Open Question 1). Done: `measurements.md`; led to masking + Drain.

## 8. Docs

- [ ] 8.1 `CONTEXT.md`: add Pattern, Patterns (group), Pattern condition, New since; reword Bottom View (group list), Scope and Filter (pattern conditions), Values behind a wildcard. Compare's definition does not change.
- [x] 8.2 Settle ADR-0042 (status Accepted) once the open questions are answered. Done 2026-12-19.
