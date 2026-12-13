# 10: Tokens in the Device and Command tabs

**What to build:** The Device and Command tabs read every length, text size, weight and radius from `kit` tokens and builders. No look changes beyond the folds decided in 01.

**Blocked by:** 01, 02, 04

**Status:** ready-for-human

Files: `devices/tab.rs`, `devices/files.rs`, `devices/settings.rs`, `commands/tab.rs`. Literal lengths today (not counting 0 and 1): 360.

- [ ] No `px(<number>)` other than 0 and 1 in these files; a length that is truly one of a kind is a named constant with a reason
- [ ] No `FontWeight(<number>)` and no `text_size(px(<number>))`
- [ ] Hand-built bars, rows, buttons, fields and chips use the `kit` builders of 04
- [ ] Seen in the app before and after: the part looks the same apart from the folds of 01

## Comments

2026-12-13, agent: Code done (1f9c222, merged): 4 files at 0 literals. Left: look in the app; segments 24 pt vs `segment_btn` 22 pt, not moved.
