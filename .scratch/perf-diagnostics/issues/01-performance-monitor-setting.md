# 01: Performance Monitor in Settings and the Palette

**What to build:** A user turns nsh's performance monitor on and off without a terminal. Settings › Appearance gets "Performance Monitor": Off / Frame rate (the collapsed pill) / Panel (the whole panel). It applies at once, is kept for the next launch, and the Palette has a command to toggle it (Off ↔ the last shown mode, Panel the first time). `NSH_FPS` at launch still works and wins over the setting for that run.

While the monitor is on, its `nsh::fps` lines reach the app's in-memory log, so an agent reads them over MCP (`app_logs`) with no other change.

**Blocked by:** None (can start immediately).

**Status:** ready-for-agent

- [ ] The setting shows, applies at once in every window, and is kept across launches; Off by default.
- [ ] The Palette command toggles it, and Settings shows the new value.
- [ ] `NSH_FPS=1` at launch shows the panel whatever the setting.
- [ ] With the monitor on, `app_logs` returns `nsh::fps` lines (a test through the MCP tool or the log ring).
- [ ] Checked by hand on macOS; on the Windows Cloud PC the user turns it on and sends a screenshot of the panel while dragging the scroll bar (fills the gap of `nsh-smooth-scroll` ticket 09).
