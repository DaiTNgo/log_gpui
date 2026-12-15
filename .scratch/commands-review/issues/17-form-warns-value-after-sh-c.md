# 17: The form warns when a value goes where a shell reads it as a command

**What to build:** The Terminal Command form warns its author when a value (`{1}`, `{name}`) is placed where a shell runs it: after `sh -c`, `bash -c`, `zsh -c`, `eval`, `sudo`, `xargs`, `env`, `exec`, `nohup`, `watch`, `ssh <host>`.

**Blocked by:** None

**Status:** resolved

Ticket 08 left this open: `safe_word` checks one word, but `sh -c {1}` runs that word as a command
(e.g. `reboot`).

Decided 2026-12-15 (user): only a warning in the form; agents may still run such a command (no MCP refusal).

- [x] One line under the step in `commands/tab.rs`, e.g. "{1} goes after `sh -c`: a value typed there runs as a command"
- [x] Unit test of the check in `engine.rs`

## Comments

- 2026-12-15: done. `engine::shell_runs_value(step, spec)` (pure, a rough shell split that keeps quoted text whole) finds `{1}`/`{args}`/a `{name}` that goes after `sh|bash|zsh -c` (the code string only: `sh -c '…' _ {1}` is fine), `eval`, or as the command of `sudo`, `xargs`, `env`, `exec`, `nohup`, `watch`, `ssh <host>` (past their options, and the value of those that take one), nested too (`sudo sh -c '{1}'`). The form shows one line under the Script field per such step ("Line 2: {1} goes after `sh -c`: a value typed there runs as a command"; no line number for a one-step script), in the warning text color. No MCP refusal. Unit tests in `engine.rs`. Not compiled or run here.
