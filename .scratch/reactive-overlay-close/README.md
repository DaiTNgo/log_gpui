# Reactive updates that close tooltips, popovers and the toast

Review of 2026-12-14: does a reactive UI update in `log_nsh` close a tooltip, a popover or the toast?

## How nsh 0.9.0 rebuilds (read in `nsh-core-0.9.0`)

- `dynamic(f)` runs `f` again whenever a signal it read changes (`element/flow.rs`, `Region::Dynamic`). A `signal(v)` of a `PartialEq` type skips a `set` of an equal value; `update` and `signal_with(.., Never)` always notify. `w.file` still notifies on every Live batch because `SharedSpace::eq` is `Arc::ptr_eq` (corrected 2026-12-14, see `.scratch/signal-placement/README.md`). `computed` compares with `PartialEq`.
- When the body runs again, plain elements are **matched with the old nodes** by tag, in order, and patched in place (`core/components.rs`, `match_children` / `match_child`). A node that is kept keeps its `.tooltip(...)` (`reconcile_given_tooltip`) and its hover state. So a re-run alone does **not** close a tooltip.
- A `dynamic` / `when` / `each` **nested inside** that body is a new region on every run (`bind_region`). The old one is released with all its nodes, and a node's tooltip goes with it (`overlay.rs`, `tooltip_released`). The new node gets no mouse-enter until the pointer moves, so the tooltip stays closed. An `overlay()` inside it is made again too, and a press that started on an old node is lost.

So the risk is: **an outer `dynamic` that tracks a signal set on every Live batch, with a nested region that holds a tooltip, a popover or a button.**

## Signals set on every Live batch

`live::take_in` (`live/mod.rs` ~611): `w.file.set(...)`, `w.stats.set(...)`, `w.put_loaded` → `w.spaces.set(...)`, and `show_info` → `w.live.info.update(...)`. Anything that reads one of these tracked runs again on each batch.

## Tickets

| # | What | Status |
|---|---|---|
| 01 | Terminal: the Bottom View rebuilds the Terminal on every Live batch (pinned-command tooltips, the `/` list) | resolved (f9c387d) |
| 02 | Terminal on a side: the whole Bottom View is made again on every Live batch (Find history popover, Find field) | resolved (f9c387d) |
| 03 | Log Spaces dock: the ⋯ slot and drop line of every row are made again on every Live batch | resolved (5d90edd) |
| 04 | Toast: a Live note replaces an Undo toast | resolved: option 3 |
| 05 | Devices file list: made again on every transfer progress chunk, ⋯ menu included | resolved (6bcdb77), GUI check not done |

## Looked at, no problem found

- Toast itself: `toast_view` is a `when` on `toast.is_some()`, outside any region that ticks. It closes only on its 6 s timeout, on Undo, or when another note replaces it (ticket 04).
- Picker menus (`picker_ui::pop_menu`): open state is the global `w.pk.opt.pop`, closed only on purpose (nav, typing, Options). The menu is a plain view, so a re-run of the footer patches it in place.
- Search / Find history (`history::list`): a `when` on `hist.open`, fine as long as its parent is not rebuilt (see 02).
- Command result head (`commands/tab.rs` `result_head`) runs again on every output line, but has no nested region: its tooltip and Stop button are kept.
- Right-click menus (`popup_menu`, `popup_menu_at`) are native and modal: no re-run reaches them.

Not checked in the running app: each ticket asks for a test or a GUI check first.
