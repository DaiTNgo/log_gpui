# 09: Tokens in the Start, Settings and Log Format pages

**What to build:** The Start, Settings and Log Format pages read every length, text size, weight and radius from `kit` tokens and builders. No look changes beyond the folds decided in 01.

**Blocked by:** 01, 02, 04

**Status:** ready-for-human

Files: `start.rs`, `settings.rs`, `log_format_ui.rs`. Literal lengths today (not counting 0 and 1): 301.

- [ ] No `px(<number>)` other than 0 and 1 in these files; a length that is truly one of a kind is a named constant with a reason
- [ ] No `FontWeight(<number>)` and no `text_size(px(<number>))`
- [ ] Hand-built bars, rows, buttons, fields and chips use the `kit` builders of 04
- [ ] Seen in the app before and after: the part looks the same apart from the folds of 01

## Comments

2026-12-13, agent: Code done (72e00cc, merged): 3 files at 0 literals; ratchet table now empty. Left: look in the app; controls not moved to kit builders (heights/colors differ) — owner to say.
