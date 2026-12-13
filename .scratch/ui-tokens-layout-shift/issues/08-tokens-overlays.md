# 08: Tokens in the overlays

**What to build:** The overlays read every length, text size, weight and radius from `kit` tokens and builders. No look changes beyond the folds decided in 01.

**Blocked by:** 01, 02, 04

**Status:** ready-for-human

Files: `picker_ui.rs`, `palette_ui.rs`, `theme_ui.rs`, `space_ask.rs`, `live/picker.rs`, `live/ui.rs`. Literal lengths today (not counting 0 and 1): 320.

- [ ] No `px(<number>)` other than 0 and 1 in these files; a length that is truly one of a kind is a named constant with a reason
- [ ] No `FontWeight(<number>)` and no `text_size(px(<number>))`
- [ ] Hand-built bars, rows, buttons, fields and chips use the `kit` builders of 04
- [ ] Seen in the app before and after: the part looks the same apart from the folds of 01

## Comments

2026-12-13, agent: Code done (be2c6c0, merged): 6 files at 0 literals. Left: look in the app; palette tag/key cap and space_ask button not on kit builders (sizes differ).
