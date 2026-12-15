# 02: `tests/live.rs` stops at the picker's "Open into" menu

**Status:** resolved (merged into main, 8acb925e)

**Blocked by:** 01 (to run it on main)

## What happens

On `ca77a73`, `cargo test --test live` fails at `tests/live.rs:162`:

```
`id:picker-backdrop` is covered: a press there reaches `id:pk-into-new`
```

The step "Open Files of this Mac does not offer the Live space" opens the "Open into" menu (`id:pk-into`), checks it, then presses the backdrop to close the picker; the menu is still open and covers the backdrop's press point.

`live_log_spaces` is one long scenario, so **everything after line 162 never runs**: new lines, Pause/Resume, Clear, lost connection + Break, rotation, Next/Previous Break, Load more + Full Read Limit, the menu of a Live space not shown, Remote Command, palette Live commands, one-Device rule in the picker, Rename, Remove + Undo, Remove from Log Space, closing the last tab, Live Glob + Gone, Open Device, a Live space of this Mac, Focus Tab keeping up.

## What to find out / build

- Is it the test (it should close the menu first, Esc, or press elsewhere) or the app (a press outside the menu should close the menu and the picker, or the menu should close itself)? Decide from what the user would expect, then fix that side.
- Then run the whole scenario and file what else fails.

## Comments

2026-12-15: The test was wrong, not the app: picker menus close only by their choice, an item, or the picker closing, and the harness presses the backdrop at a point the Into menu covers. The test now presses `id:pk-into` again, checks the menu closed, then presses the backdrop and checks the picker closed. Later steps were read against today's code: no id or text drift found. Nothing compiled or run.

2026-12-15: merged into main through `devices-review-integrate` (8acb925e); its tests pass on the merged code.

2026-12-15: 02: main had already fixed it another way (a press on the backdrop corner); only the assert that the picker closes was kept.
