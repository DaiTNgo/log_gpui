# 03: "Connection Types it runs on" and "ask before running" are not there

**What to build:** The two Terminal Command options CONTEXT.md promises, or CONTEXT.md says what is really there.

**Blocked by:** None

**Status:** resolved

CONTEXT.md (**Terminal Command**): "It names the Connection Types it runs on and is not offered on a Device of another type. It may … ask before running".

- `commands/model.rs` `CmdDef` has no such keys, and it is `#[serde(deny_unknown_fields)]`: a user who writes `confirm = true` or `types = ["ssh"]` gets the whole file refused ("unknown field"), every command of that Set gone.
- Which Devices can run is only `Device::supported()` (`kind == Ssh`), the same for every command.
- Nothing asks before a run: a double click or a Shortcut runs at once (e.g. a `restart` on prod).

- [ ] Decide per option: build, or take out of CONTEXT.md
- [ ] If "ask before running" is built: a key in `commands.toml`, a checkbox in the Commands tab, asked in the Terminal and in the result view

## Comments

2026-12-14, review at 369a7f8: not changed (code and CONTEXT.md as before).

2026-12-15, agent: merged in 6766d54. `types = [...]` and `ask = true` in `commands.toml`, in the Commands tab form ("Runs on" types, "Ask before running"). Types filter "Run on", the Terminal's `/` list, pins and `/help`, and `steps_on` refuses another type. Ask: "Run /x on dev?" in the result view (over the console) and in place of the Terminal prompt; Enter runs, Esc cancels; over MCP a command that asks is refused. Tests in `tests/commands.rs`, model.rs, store.rs — pass.
Left open: a nested command that asks is asked once, for the outer one; MCP `list_commands` still marks such commands runnable (refused at run); `crates/log_nsh/README.md:72` says Terminal Commands never run over MCP (out of date).
