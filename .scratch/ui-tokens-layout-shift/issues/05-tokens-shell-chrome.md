# 05: Tokens in the title bar, tab bar, status bar and left dock

**What to build:** The title bar, tab bar, status bar and left dock read every length, text size, weight and radius from `kit` tokens and builders. No look changes beyond the folds decided in 01.

**Blocked by:** 01, 02, 04

**Status:** ready-for-human

Files: `title.rs`, `tab_bar.rs`, `status_bar.rs`, `left_dock.rs`, `devices/dock.rs`, `commands/dock.rs`, the frame in `lib.rs`. Literal lengths today (not counting 0 and 1): 297.

- [ ] No `px(<number>)` other than 0 and 1 in these files; a length that is truly one of a kind is a named constant with a reason
- [ ] No `FontWeight(<number>)` and no `text_size(px(<number>))`
- [ ] Hand-built bars, rows, buttons, fields and chips use the `kit` builders of 04
- [ ] Seen in the app before and after: the part looks the same apart from the folds of 01

## Comments

2026-12-13, agent: Code done (ee19fa3, merged): 7 files at 0 literals. Left: the look in the app before/after. Not moved to `list_row`/`dialog_surface` (ground, border and radius differ). Commands footer is 30 pt (FIELD_H), not in line with the 28 pt bars: owner to say.
