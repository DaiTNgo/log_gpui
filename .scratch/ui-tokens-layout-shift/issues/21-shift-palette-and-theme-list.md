# 21: Layout shift in the Command Palette and the theme list

**What to build:** Both lists keep one size while the user types.

**Blocked by:** none

**Status:** ready-for-human

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `palette_ui.rs:644-683` (dialog `max_h` 560, list `max_h` 470, no fixed height) | Each keystroke; the "No command matches" block | The dialog's height follows the result count: the foot and bottom edge jump between about 150 and 560 pt | A fixed dialog or list height | likely |
| 2 | `theme_ui.rs:255`, `:282`, empty state at `:217` | Typing in the field | Same: the foot and bottom edge jump | A fixed height | sure |
| 3 | `theme_ui.rs:318`, `:332` | A theme with a long name is chosen | The control (min 180) widens: ↺ moves, the help text may wrap again | Fixed width and truncate | unsure |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

## Comments

2026-12-13, agent: Row 2 fixed (be2c6c0). Open, need the app: 1, 3.
