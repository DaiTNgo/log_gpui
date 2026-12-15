# 01: Stop does not stop the command on the Device

**What to build:** Stop in a Commands tab (and closing the tab) ends the shell step on the Device, not only the output shown.

**Blocked by:** None

**Status:** resolved

Found by reading the code at b86cc40.

- `commands/run.rs` `stop()` / `closed()` only bump the run id, so `TabSink::live()` turns false and what comes next is dropped.
- `commands/engine.rs` `shell()` runs `device::remote().exec(...)` on a plain `std::thread::spawn`; `Remote::exec` (`device/remote.rs:83`, `device/ssh.rs:320`) has no cancel and no timeout. After Stop the thread and the SSH exec channel stay until the command ends on its own.
- A step that never ends (`journalctl -f`, `tail -f`, `top`, a hung `curl`) keeps running on the Device and keeps a thread in the app for the rest of the run, once per Stop/Run again. The UI says "stopped".
- No test presses `cmd-res-stop` (`tests/commands.rs`).

- [ ] Stop closes the exec channel (or kills the process) and the thread ends
- [ ] Closing the Commands tab does the same for a running step
- [ ] A headless test: a step that never ends, Stop, the fake sees the exec cancelled

## Comments

2026-12-14, review at 369a7f8: not changed (`engine.rs`, `run.rs`, `device/` untouched). It now matters more: `mcp/term.rs` runs Terminal Commands for agents, and past `timeout_s` the call answers but "the run goes on whatever happens to the call". An agent has no Stop at all, so a step that never ends (`journalctl -f`) runs on the Device and keeps a thread for the rest of the app's run. `Capture` (`term.rs:148`) also keeps every line in memory, with no cap, and sends it all back in one answer.

2026-12-15, agent: merged in 6766d54. `Remote::exec` takes a `stop` flag; SSH ends the step with `ExecStream::terminate` (TERM, then the channel closed), checked every 200 ms; `engine::shell` sets it on Stop, tab close or drop. Over MCP the run ends at `timeout_s` and the answer carries what was printed, `stopped`, `ok: false`; output kept is the last 256 KiB (16 KiB a line). Tests: `tests/commands.rs` (Stop and tab close, the fake sees the cancel), `tests/mcp_agent_group.rs` (`follow` with `timeout_s: 1`), `the_output_kept_is_bounded` — all pass.
Left open: a command that ignores TERM (no pty, so no SIGHUP) may linger until it writes; the Terminal console has no Stop; Commands tab output is not capped; connecting inside `exec` cannot be cancelled.
