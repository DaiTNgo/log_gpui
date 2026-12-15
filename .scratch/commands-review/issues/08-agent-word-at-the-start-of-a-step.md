# 08: An agent's word at the start of a step can still pick what runs

**What to build:** A value an agent passes can only be an argument, never the command a step runs.

**Blocked by:** None

**Status:** resolved

Found by reading `src/mcp/term.rs` and `src/commands/engine.rs` at 369a7f8. Low: it needs a
command whose author starts a step with a value (`run = "{1}"`, `run = "{cmd} --status"`).

- `safe_word` allows `/`: in `steps_on`, a step filled to `/other …` is taken as another Terminal
  Command, so the agent picks which named command runs (still only named ones, still on a Device
  agents may use).
- `safe_word` allows `=`: a step filled to `LD_PRELOAD=/tmp/x.so ls` sets an environment variable
  for the command the author wrote.

Smallest fix: in `steps_on`, decide whether a step is `/…` from the step as written, before
`fill()`; and refuse an agent's word at the very start of a step (or one that looks like `NAME=`).

- [ ] A step is a nested Terminal Command only when its author wrote `/` first
- [ ] An agent's word cannot be the first word of a shell step, or cannot be `NAME=value` there
- [ ] Unit tests beside `only_plain_words_pass`

## Comments

2026-12-15, agent: merged in 6766d54. Nested `/command` is read from the step as written. Over MCP (`agent_steps_on`) a command is refused when a value stands where a command or a variable's name is (`value_at_head`: start of a step, after `; & | ( )`, past `NAME=value` and `sudo env nohup …`). Unit tests pass.
Left open: values inside another shell (`sh -c {1}`) and after a wrapper option with its own value (`sudo -u root {1}`) are not caught.
