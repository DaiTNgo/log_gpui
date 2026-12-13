# 07: Tokens in the Bottom View and its parts

**What to build:** The Bottom View and its parts read every length, text size, weight and radius from `kit` tokens and builders. No look changes beyond the folds decided in 01.

**Blocked by:** 01, 02, 04

**Status:** ready-for-human

Files: `bottom/*.rs`, `focus_pane.rs`, `bookmarks.rs`, `inspector.rs`, `terminal.rs`. Literal lengths today (not counting 0 and 1): 258.

- [ ] No `px(<number>)` other than 0 and 1 in these files; a length that is truly one of a kind is a named constant with a reason
- [ ] No `FontWeight(<number>)` and no `text_size(px(<number>))`
- [ ] Hand-built bars, rows, buttons, fields and chips use the `kit` builders of 04
- [ ] Seen in the app before and after: the part looks the same apart from the folds of 01

## Comments

2026-12-13, agent: Code done (9106c29, merged): 6 files at 0 literals. Left: look in the app.
