# 08: `com.example.lognsh` app id on Windows and Linux

Status: resolved (in main; the window grouping on Windows not checked)

**Problem:** `main.rs:22` passes `app_id: "com.example.lognsh"` (Linux and Windows only) and `nsh.json`
has the same `id`. The id is what the OS groups windows by: on Windows the taskbar button / pinned
shortcut and toast notifications; on Linux the `.desktop` file a GNOME/KDE dock matches the window
with (wrong id → generic icon, a pinned launcher that opens a second, ungrouped button). The window
title (`log_nsh`) is what the taskbar and Alt+Tab show, since the in-app bar hides the system one.

**What to do:** Pick the real reverse-DNS id once and use it in both places (and in any installer /
`.desktop` file `nsh package` writes). Decide whether the taskbar title should be a nicer name than
`log_nsh`, or follow the shown Log Space (`WindowRef::set` title) like other editors.

- [ ] One id, not `com.example`, in `main.rs` and `nsh.json`
- [ ] Windows taskbar: pinned app and running window are one button with the app icon

## Comments

2026-12-14, user decision: the id is `com.open.log` (main.rs `app_id`, nsh.json `id`). The generated `.nsh/rust/*` hosts are gitignored and pick it up from nsh.json the next time the nsh CLI regenerates them. Taskbar title stays `log_nsh` (`APP_NAME`).
