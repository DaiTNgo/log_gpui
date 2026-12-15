# 15: list_commands says a command that asks is runnable

**What to build:** MCP `list_commands` marks a Terminal Command with `ask = true` as not runnable, with why.

**Blocked by:** None

**Status:** resolved

`src/mcp/cmds.rs` `runnable()` (~100) checks the Device and the switches, not `ask`; `run_command`
then refuses it (`src/mcp/term.rs`). An agent learns it only by trying.

Decided 2026-12-15 (user): keep it listed, `runnable: false`, with a reason such as
"/restart asks before running: only the user runs it".

- [x] `runnable()` refuses a command that asks (or a step that runs one that does), with that reason
- [x] Unit test beside the existing `restart["needs"]` test in `mcp/cmds.rs`

## Comments

- 2026-12-15: done. `mcp::term::asks_user` (from `Loaded::asker`, the same check `run_command` refuses with) says "/deploy asks before running: only the user runs it", "(via /deploy)" for a command whose steps run one that asks; `list_commands` keeps it listed with `runnable: false` and that reason, said before the switches (Allow devices on or off, an agent never runs it). Test in `mcp/cmds.rs` beside `restart["needs"]` (`/deploy` asks, `/ship` runs it). The tool's description says so. Not compiled or run here (code-only session).
