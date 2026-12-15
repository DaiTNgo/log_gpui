# 10: The Device settings form is made again on every keystroke

**Status:** needs-info

**Blocked by:** a GUI check (does the caret jump?)

## What happens

`devices/settings.rs:113-117` (also `:35`, `:159`, `:260`, `:330`): the form `dynamic` is gated by a `shape` memo, but its body also tracks `draft()`, `dev.list` (`head`, `route`) and `prefs`. `edit()` writes `drafts` on every keystroke. So each keystroke runs the whole form again: every `field` (each with a new `signal`), the `remove()` "Delete?" confirmation (`:356`) resets, the tag field text resets. The inputs are plain elements, so they may be patched in place with the caret kept: **not known**.

The only thing that needs per-edit updates is `head`'s `changed` and the Save / Revert buttons.

## What to build

First a GUI check: type in a Device field; does the caret jump, does an open "Delete?" close? If yes (or to be safe): read the draft `untracked` in the body, put `changed` and the buttons in their own small `dynamic` or leaf bindings.

## Done when

- [ ] The check's result is written here.
- [ ] If it jumps: a test that a keystroke does not run the form body again; Delete? stays open while typing.
- [ ] Only the related tests run (`devices`).
