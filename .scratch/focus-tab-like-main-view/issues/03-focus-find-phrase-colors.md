# 03: Focus Find colors each Phrase, as CONTEXT.md says

Status: resolved

**What to build:** Focus Find's finds in the Focus Tab's rows use the Phrase colors, not one yellow. CONTEXT.md › **Match**: the hue of a Phrase is the same "in Search and in Focus Find"; a chosen hue holds "on every surface".

## Found (code, 2026-12-15)

`focus_pane::painted` builds the Find layer with `hit_spans(&c.ranges(s), |_| 0)` and paints every find `pal::FIND` (the find stood on: `pal::FIND_CURRENT`). It has done so since before `d427c685` (solid-kiss-refactor 16), which only moved it.

`.scratch/search-keyword-colors/issues/04-focus-pane-colors.md` asks for exactly this, is marked `resolved`, but its checkboxes are all unticked and the code does not do it. Its first half (Search Matches in the Focus Tab on Phrase colors) is done.

## Open question (for triage)

How does the find stood on stay visible once finds are colored? Search marks the Current Match "stronger, plus an outline" (CONTEXT.md › Match); the same treatment for Focus Find would keep one rule.

## Acceptance

- [x] Each distinct Phrase of Focus Find has its Phrase color (same hash, separation and chosen hues as Search)
- [x] A Phrase in both Search and Focus Find shows one color
- [x] The find stood on is marked as the Current Match is
- [x] Close or update `search-keyword-colors/04` so its status matches the code
- [x] Builds on 01 (field backdrop) and 02 (one painter); can land alone if needed

## Answer

Each Focus Find Phrase is painted in its Phrase color by the one painter (commit 2a525383); the find stood on is stronger (`hit_bg(c, find_here)`), like the Current Match. Neither has an outline yet: `layers::Paint` has none, so "stronger, plus an outline" in CONTEXT.md is stronger only, in both. Tests and the running app checked by the owner 2026-12-15.
