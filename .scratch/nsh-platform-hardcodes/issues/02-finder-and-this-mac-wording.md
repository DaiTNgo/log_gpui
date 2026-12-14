# 02: "Finder" and "This Mac" in the UI on Windows/Linux

Status: resolved (merged into main; not built or tested yet)

**Problem:** On Windows the UI talks about the Mac:
- `actions.rs:179` menu item "Reveal in Finder", `actions.rs:185` toast "Showed … in Finder"
- `devices/files.rs:750` "Show in Finder"
- `picker_ui.rs:1045,1047` "This Mac" heading, "Browse this Mac…", `ic::MAC` icon
- `commands/mod.rs:342,452` "open a log file from this Mac first"
- `devices/settings.rs:268-269` "This Mac → …"
- `live/mod.rs:213` and `left_dock.rs:179` `THIS_MAC = "This Mac"`

**Careful:** `live::THIS_MAC` is not only a label — it is the device name compared in
`picker_ui.rs:210`, `terminal.rs:61`, `live/mod.rs:240`. Check whether it is also written into
saved workspaces / Live Log Spaces before renaming; if so, keep the stored key and change only the
shown text (or migrate). `left_dock.rs:179` is a second copy of the same constant: make it one.

**What to build:** Platform words: "Reveal in Finder" / "Show in Explorer" / "Show in folder";
"This Mac" / "This PC" / "This computer" (decide the words in triage), and an icon that is not a Mac
off macOS. Same `Platform` switch as ticket 01.

- [ ] No "Finder" or "Mac" in shown text on Windows/Linux
- [ ] Saved workspaces from before still open their local live files
- [ ] One `THIS_MAC`-like constant, display text separate from the stored key

## Comments

2026-12-14 — done by a parallel agent, commit eb3cd41, merged into main. Words in new `os_words.rs` (Windows: Show in Explorer / This PC; Linux: Show in Folder / This Computer). `"This Mac"` is persisted in saved Live Log Spaces (`SourceSpec::RemoteFile { device }`), so it stays as the internal key `os_words::LOCAL_DEVICE`; only shown text maps it. Duplicate constant in left_dock.rs removed. `ic::MAC` (a plain monitor) renamed `ic::COMPUTER`. Check: Copy path on a Live file now copies the shown form (`This PC:C:\…`); new local Live spaces get the platform word as default name.
Not compiled, tests not run (parallel agents: code only): checkboxes left open until a test run.
