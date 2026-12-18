# 09: Ctrl-click adds lines to the selection on macOS (log grid)

Status: resolved

**Problem:** The two lists that select rows treat modifiers differently on macOS:

- Devices list, `crates/log_nsh/src/devices/mod.rs:1790` `row_pressed`: on macOS only ⌘ adds a row
  (`mods.cmd`); off the Mac Ctrl or Cmd. This is the platform's way.
- Log grid gutter, `crates/log_nsh/src/grid.rs:477`: `e.modifiers.cmd || e.modifiers.ctrl` on every
  platform, so on macOS ⌃-click also adds a line. On a Mac ⌃-click is the secondary click (context
  menu), so the same gesture means two things in one app. Same mix in the drag check at `grid.rs:481`.

Decision (2026-12-18): keep each OS's own conventions; this is a mismatch with them, not a style choice.

**What to build:** One helper for "adds to the selection" (⌘ on macOS, Ctrl or Cmd elsewhere), taking
the platform as a parameter like `picker::Platform` users do, and use it in both places. Do not change
what Shift does.

- [ ] macOS: ⌃-click in the log gutter does not add a line; ⌘-click does
- [ ] Windows/Linux: Ctrl-click adds a line, in the grid and in the Devices list
- [ ] Devices list behaviour unchanged on every platform
- [ ] Unit test of the helper for the three platforms

## Comments

2026-12-18 — done. `picker::Platform::adds_to_selection` and `is_secondary_click` (platform as a parameter, unit test `adds_to_selection_follows_each_platform`). The Devices list and the log gutter both use it. On macOS a ⌃-press in the gutter now does nothing (neither adds nor resets the selection), so the lines' menu opens on what was selected. Not checked in the running app.
