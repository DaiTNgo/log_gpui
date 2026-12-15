# 02: Device Variables are in CONTEXT.md but not in the app

**What to build:** A Device keeps named values (`log_dir = /srv/api/logs`) that a Terminal Command uses as `{log_dir}`; or CONTEXT.md drops the term until it is built.

**Blocked by:** None

**Status:** resolved

CONTEXT.md defines **Device Variable** and says a Terminal Command "may use its arguments and Device Variables". In the code:

- `device::Device` (`device/mod.rs:88`) has no variables field; the Device form has none.
- `commands/engine.rs` `fill_device()` fills only `{device}` and `{user}`.
- A script with `{log_dir}` is taken as a value to ask (`tab.rs` makes it an `<arg>`), so the user is asked for it on every run.

- [ ] Decide: build it, or take it out of CONTEXT.md
- [ ] If built: kept per Device, edited in the Device form, filled before the asked values, a test

## Comments

2026-12-14, review at 369a7f8: not changed (code and CONTEXT.md as before).

2026-12-15, agent: merged in 6766d54. `Device.variables` (ordered), kept in `devices.json` for every kind (old files read), copied by Duplicate, edited as `name = value` lines in Device Settings. A `{name}` the Device fills is not asked on that Device (`engine::spec_on`); the Device's values go in before the typed words. Tests: `tests/device_variables.rs`, unit tests in engine.rs and device/mod.rs — pass.
Left open: the `/` list, pins and the Commands dock still show every `<value>` of `args`, also those the Device fills; MCP `edit_device` cannot set variables (maybe wanted).
