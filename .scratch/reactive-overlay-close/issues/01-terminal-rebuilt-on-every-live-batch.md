# 01: The Terminal is made again on every Live batch

**Status:** resolved (merged f9c387d)

**Blocked by:** None

## What happens

On a Live Log Space that follows a Device, with the Terminal as the open tab of the Bottom View (its default place), the Terminal's body is rebuilt each time new lines arrive.

- `bottom/view.rs` ~561: the open tab's body is `dynamic(move || { let k = w.bottom.tab.get(); let ok = present(w, k) && …; untracked(|| body(w, k)) })`.
- `bottom::present(w, Terminal)` → `terminal::has_terminal` → `device_name` reads `w.file.with(...)` and `live::device_of` reads `w.live.info.with(...)`, both tracked. Both are set on every Live batch (`live::take_in`).
- So `terminal::body` runs again. Its nested regions are new each time and the old ones are released:
  - `dynamic(move || pins_row(w))` (`terminal.rs` ~954): every pinned-command chip and the "Commands dock" button. **Their tooltips close** on each batch, and a click that started before a batch is lost.
  - `dynamic(move || match listed(w) …)` (~1005): the `/` list popup is made again: hover lost, the pin toggle's tooltip (~827) closes.
  - `when(t.focused …)`: its keys are bound again.

`pins_row` also reads `w.file` / `w.live.info` / `w.dev` itself (`server(w)`), so its own region runs on every batch too. Its nodes are kept (no nested region), but the work is done each time.

## What to build

- One memo for "the Device the shown Live Log Space follows": `computed(move || device_name(w))` (it compares with `PartialEq`, so a batch with the same Device does not notify). Make `has_terminal`, `server` and `bottom::present` read it, or keep the memo in `Ws` / `Term` and read it there.
- The open-tab body in `bottom/view.rs` depends only on the tab, its place and whether it is present (a memo), not on `w.file`.
- `pins_row`'s region tracks only the pins, the Device's name and the loaded commands.

## Done when

- [ ] A test (in `tests/`, a Live Log Space on `FakeRemote` with the Terminal open): the Terminal's body and the pinned row are not made again when a batch of lines arrives (count the runs, or check a chip's node id stays the same).
- [ ] The same with the `/` list open: it stays the same node across a batch.
- [ ] GUI check: hover a pinned command while lines arrive; its tooltip stays.
- [ ] Only the related tests run (`cargo test --test <name>`), no full suite.

## Comments

2026-12-14 (devices review): merged in f9c387d with `tests/terminal_live_batch.rs`, which passes on ca77a73. Status was still ready-for-agent here.
