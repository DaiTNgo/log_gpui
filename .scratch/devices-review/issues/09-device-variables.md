# 09: Device Variables do not exist

**Status:** wontfix (duplicate of commands-review 02)

**Blocked by:** None

## What happens

CONTEXT.md, **Device Variable**: a named value kept with one Device (`log_dir = /srv/api/logs`) that a Terminal Command uses, so one script serves Devices that differ only in such values; the Device's name and user are usable too.

`device::Device` has no variables field, Device Settings has no section for them, and `commands/` only knows the arguments typed when a command runs (`commands/tab.rs` `vars_of`).

## What to build

A Variables section in Device Settings (name = value rows, kept in `devices.json`), and command scripts expanding them (plus the Device's name and user) when run on that Device; a missing variable stops the run with a note naming it. Test with FakeRemote `exec`.

## Comments

2026-12-15: `Device.vars` kept in devices.json, copied by Duplicate, Variables section in Device Settings after Tags. Same `{name}` syntax as arguments; order: typed value, Device Variable, `{device}`/`{user}`, empty if optional, else the run stops before sending anything with a note naming it. Behaviour changes: with a Device known, a required argument neither typed nor a variable now stops the run (it used to become empty); `{user}` and `${x}` are no longer arguments. Merge note: conflicts with 405d3ad (per-Device Agents box) in device/mod.rs, device/store.rs, devices/settings.rs. `tests/device_variables.rs`. Nothing compiled or run.

2026-12-15, decided by the user: the branch is dropped, not merged: Device Variables were built and merged by commands-review 02 (6766d54) on the same files; this branch was cut before it.
