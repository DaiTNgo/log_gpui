# 13: A step that never ends locks the Terminal

**What to build:** The user can stop what the Terminal is running and type again.

**Blocked by:** None

**Status:** resolved

`terminal.rs`: while a step runs `busy` is true and Enter is ignored (`:462`); there is no Stop (ticket 01 gave Stop to the Commands tab and MCP only). `!tail -f /var/log/x` or `/follow` leaves the Terminal at "running…" for the rest of the run: nothing typed runs, pins and Shortcuts do nothing visible.

Smallest fix: while busy, a Stop in the prompt row and ⌃C stop it (the `stop` flag `engine::shell` already has, through the Terminal's sink `live()`).

- [ ] Stop and ⌃C end the step on the Device; the prompt comes back
- [ ] A headless test with the fake's never-ending `tail -f`

## Comments

2026-12-15, agent: merged in c7c5d2be. While a command runs, the prompt row has Stop, and ⌃C from the field stops it (⌘C copy untouched on a Mac); the step is ended on the Device, "Stopped" shows, the prompt comes back. Test: `tests/terminal_ask_stop.rs` (Stop and ⌃C, the fake sees the cancel).
Left open: Stop ends every Terminal run in flight (pins can start a second).
