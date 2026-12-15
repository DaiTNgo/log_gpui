# 08: Commands: a keystroke saves and reloads everything, and the result view remakes every line

**Status:** ready-for-agent

**Blocked by:** None

## What happens

**Keystroke cascade.** `commands/tab.rs:140-147` (`set_field`, `save`) calls `terminal.rs:277` (`reload_now`) and `:288` (`register`). One keystroke in Script or About does two `drafts.update`s, a file write, `loaded.update(stamp.clear())` then `loaded.set(load(..))`, and registers every Terminal Command again in `palette.commands`. Every `w.term.loaded` reader runs: the Commands dock list (`commands/dock.rs:129`, all rows and the `add_set` panel), the dock head, Terminal pins, the `/` list, the tab header (`:197`) and note (`:227`), palette readers. The tab's own inputs are safe (`edit_body` is built `untracked`).

**Result view.** `commands/tab.rs:385-405` and `:325-330`: the `dynamic` reads `w.cmds.runs.with(.. .cloned())`, a clone of the whole `Run` (all lines), and `runs` is written once per output line. The view makes a row per line, with no list virtualisation, on every output line: quadratic on a long output. The head (`top`) clones all lines to read only the status. The scroll is outside the `dynamic`, so its offset stays; a text selection may not.

**Name change.** `commands/tab.rs:130` `save` with a rename does `w.page.set(Some(np))`, which rebuilds the whole tab through the center `dynamic` (see ticket 04); it happens on blur of the Name field, so it may drop the focus of the field the user just clicked. Needs a GUI check.

## What to build

1. Debounce the save and the reload; in `reload`, set `loaded` only if the new `Loaded` differs. The dock list reads a memo of `(name, args, about, key, from)` without `run`.
2. Result lines: `each` or `nsh_core::element::list` over the lines (as the Terminal already does); `top` gets a `computed` of `(dev, status)`.

## Done when

- [ ] A test: typing five characters into Script does one save and one reload after the pause, and the dock rows keep their nodes.
- [ ] A command printing 5 000 lines: runs of the result body stay linear (count them).
- [ ] Only the related tests run (`commands`, `terminal`, `terminal_live_batch`).
