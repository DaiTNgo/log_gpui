# 04: The values a command takes: required ones not checked, optional ones never asked

**What to build:** A command that needs `<service>` does not run without it; a command whose values are all optional can still be given them from the Commands tab.

**Blocked by:** None

**Status:** resolved

- `commands/engine.rs` `fill()` puts "" for a missing word. `/logs` typed with nothing, or Enter on an empty value field (`run.rs` `submit_args`), runs `echo logs  on prod-2`; for `systemctl restart {service}` it runs `systemctl restart ` on the Device.
- `run.rs` `picked()` asks only when `c.args.starts_with('<')`: `args = "[n]"` is never asked (no way to give it from the dock), and `args = "[note] <order>"` runs without asking for `<order>`. Same test in `terminal.rs:308, :416, :757`.

- `commands/tab.rs:57` `vars_of()` leaves out `{args}` and `{device}` but not `{user}`: a script typed in the Commands tab with `{user}` gets `args = "<user>"`, the user is asked for it, and `fill()` puts the typed word in before `fill_device()`, so the Device's user is never used.

- [ ] `{user}` is not a value to ask (as `{device}`)
- [ ] A missing `<name>` value says which one and runs nothing (Terminal and result view)
- [ ] The result view asks when any value is named, `<…>` required, `[…]` optional
- [ ] Unit test in `engine.rs`, a step in `tests/commands.rs`

## Comments

2026-12-14, review at 369a7f8: not changed (`fill()`, `picked()`, `vars_of()` as before). Over MCP an agent that leaves out `args.args` runs `/restart` with `{service}` empty, so the required-value check now matters for agents too (`mcp/term.rs` `start` passes the words straight to `steps_on`).

2026-12-15, agent: merged in 6766d54. `steps_on` refuses a missing `<value>` ("/logs needs <service> … nothing ran") for the Terminal, the Commands tab (before connecting) and MCP; the result view asks when any value is named; `needs_value` replaces `starts_with('<')`; `{user}` is not asked. With ticket 02, checks use the Device's spec. Tests pass.
Left open: in the Terminal a command whose values are all optional still runs at once from a Shortcut or pin.
