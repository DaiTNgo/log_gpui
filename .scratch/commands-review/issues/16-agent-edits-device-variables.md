# 16: An agent may set a Device's Variables (with Allow devices)

**What to build:** The Device Commands `add_device` / `edit_device` (`src/devices/cmds.rs`) take the Device Variables, under the same gate as the Device's other fields.

**Blocked by:** None

**Status:** ready-for-agent

Today `ADD_ARGS` / `EDIT_ARGS` have no Variables, so an agent cannot set `log_dir`, `service`, ...

Decided 2026-12-15 (user): yes, when Allow devices is on (the same gate as editing a Device; the
`agents` box stays blocked, `gate::BLOCKED_DEVICE_FIELDS`).

- [ ] An optional `variables` argument (all of them: they replace those it has), parsed as the Settings field does (`parse_vars`), refusing lines it would not keep, with why
- [ ] Reserved names refused as in the field
- [ ] MCP test: with Allow devices on it sets them; off it is refused

## Comments
