# 20: log_nsh: kit buttons and shorter view functions

**What to build:** Buttons and rows share a few kit builders (with the hover colour built in), and the longest view functions (Files panel, palette overlay, device settings, Focus tab, live options, picker overlay) are split by visual section. Nothing looks different.

**Blocked by:** 14, 15, 16

**Status:** resolved

- [ ] Kit has button, text button and row builders; local copies are gone
- [ ] No view function over ~150 lines
- [ ] Tests pass with the same test ids; a GUI smoke shows no visual change

## Comments

2026-12-13: merged. Left for later: `focus_tab` (focus_pane.rs) was not split — main rewrote its line list (memos, Live batch) at the same time, so the merge kept main's file; `files_panel` (devices/files.rs) and the files then under edit elsewhere (bottom/view.rs, devices/files.rs, devices/tab.rs, history.rs, inspector.rs, live/ui.rs, right_dock.rs, status_bar.rs, view_bar.rs) still use the old hover chains and local buttons.

2026-12-13: leftovers merged (e737dee): every plain HOVER chain outside kit.rs now uses the kit builders; `files_panel` 368 → 16 lines, `focus_tab` 228 → 41. Not done: a GUI smoke run.
