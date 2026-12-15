# 15: list_commands says a command that asks is runnable

**What to build:** MCP `list_commands` marks a Terminal Command with `ask = true` as not runnable, with why.

**Blocked by:** None

**Status:** ready-for-agent

`src/mcp/cmds.rs` `runnable()` (~100) checks the Device and the switches, not `ask`; `run_command`
then refuses it (`src/mcp/term.rs`). An agent learns it only by trying.

Decided 2026-12-15 (user): keep it listed, `runnable: false`, with a reason such as
"/restart asks before running: only the user runs it".

- [ ] `runnable()` refuses a command that asks (or a step that runs one that does), with that reason
- [ ] Unit test beside the existing `restart["needs"]` test in `mcp/cmds.rs`

## Comments
