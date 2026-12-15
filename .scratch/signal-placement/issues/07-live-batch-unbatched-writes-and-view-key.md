# 07: A Live batch is many separate writes, and many `dynamic`s read the view key from `w.file`

**Status:** ready-for-agent

**Blocked by:** None. Related: `reactive-overlay-close` tickets 01–03 share the cause.

## What happens

`live/mod.rs:642-677` (`take_in`): `put_loaded` (→ `w.spaces`), `stats.set`, `file.set`, `unseen.set` and `info.update` are separate writes, and `batch()` is used nowhere in the crate. A write flushes at once (`reactive.rs` `write` → `run_updates`). So a region that reads both `w.file` and `w.live.info` runs twice per batch: the five `shown(w)` `dynamic`s of `live/ui.rs` (`:31`, `:157`, `:171`, `:220`, `:231`) and `status_bar.rs:97`, whose nested `status_chips` `dynamic` is made again each time.

Also, these read `w.file` or `w.spaces` only to learn a stable fact (which Log Space, which part, its name) and run per batch for nothing: `state.rs` `view_key_tracked` (~880), `live/mod.rs` `shown()` (~158, it also clones the whole `Info`), `tab_bar.rs:30`, `status_bar.rs:97`, `view_bar.rs:368` → `live/ui.rs` (`top_buttons`, `status_chips`, `follow_chip`, `top_break`, `bottom_break`), the column header `dynamic`s (`lib.rs:258`, `focus_pane.rs:1090`: `view_cols()`, `cols_hidden()`). All plain trees, patched in place: cheap, tooltips stay. Not read yet: whether the Break strips (`top_break`, `bottom_break`) hold nested regions.

Smaller effects of the same batch: `search.rs:241` effect compiles the query and writes `error`, `pending`, `found` on every batch even with an empty query (they are plain `signal`s: equal writes are skipped, but `found` etc. may differ); `status_bar.rs:160` `selection_delta` effect and `title.rs:33` (`project_name` does `.is_dir()` on each ancestor on the UI thread per batch; a stall risk on a network drive).

## What to build

1. Wrap the writes of `take_in` in `batch(|| { … })`.
2. One `Memo<Option<(u64, Option<usize>)>>` for the view key on `Ws`; `view_key_tracked` and `shown` read it; per view a `computed` of just what it draws (`(id, paused)` for the buttons, `state_text` for the chip, `(unseen, at_end, paused)` for Follow).
3. The header `dynamic`s use the `layout` memo that `grid()` already has.
4. `search.rs:241`: read `file` only when the query compiles. `selection_delta` and `title.rs`: track `w.build`.

## Done when

- [ ] A test (or counter) that a batch runs each `shown` view once, not twice.
- [ ] Tooltips and hover on the Live bar buttons stay across a batch.
- [ ] Only the related tests run (`live`, `live_row_redraws`, `spaces_sidebar_live_batch`).
