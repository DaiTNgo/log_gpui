# 16: An agent may set a Device's Variables (with Allow devices)

**What to build:** The Device Commands `add_device` / `edit_device` (`src/devices/cmds.rs`) take the Device Variables, under the same gate as the Device's other fields.

**Blocked by:** None

**Status:** resolved

Today `ADD_ARGS` / `EDIT_ARGS` have no Variables, so an agent cannot set `log_dir`, `service`, ...

Decided 2026-12-15 (user): yes, when Allow devices is on (the same gate as editing a Device; the
`agents` box stays blocked, `gate::BLOCKED_DEVICE_FIELDS`).

- [x] An optional `variables` argument (all of them: they replace those it has), parsed as the Settings field does (`parse_vars`), refusing lines it would not keep, with why
- [x] Reserved names refused as in the field
- [x] MCP test: with Allow devices on it sets them; off it is refused

## Comments

- 2026-12-15: done. `devices.add` / `devices.edit` take `variables` (text, one `name = value` a line, all of them: they replace the Device's), read by `parse_vars`; any line it would not keep (bad name, reserved `args`/`device`/`user`/digits, a name written twice) refuses the call naming the line and why (`vars_arg`). Run by an agent it needs Allow devices (`mcp::gate`, Level::Devices, no Device box: a new Device has none ticked); `agents` stays blocked. Unit test `vars_arg` in `devices/cmds.rs`; `tests/agent_commands.rs`: refused with Allow devices off, set with it on, a reserved name refused, a second call replaces them. Open: the values are not checked for shell signs (as in the Settings field); Allow devices is the guard. Not compiled or run here.
