# 17: log_nsh: palette commands with owned names and closures

**What to build:** A command in the palette carries its own id, title and action, so running a bound or Terminal command needs no thread-local, no leaked strings and no prefix parsing.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Palette commands use owned strings and a closure for run
- [ ] The running-command thread-local, the leak table and the prefix parser are gone
- [ ] Palette and keymap tests pass
