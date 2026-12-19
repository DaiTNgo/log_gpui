## Why

For Android, the log access paths note (`docs/research/log-access-paths-by-connection-type.md`, [A2]) lists two main ways to get logs: live `adb logcat`, and `adb bugreport` for QA and support. A bug report is a zip holding `dumpstate`, `dumpsys` and the logcat buffers, taken from a phone in one step. The coverage note (`connection-type-coverage-vs-log-nsh.md`) records the gap: the app has no `adb bugreport` action. `adb-files` left it out of scope. Today a user must run `adb bugreport` in a terminal, find the zip, and open it.

Decided by the user on 2026-12-19, together with `adb-server` and `adb-wifi`.

## What Changes

- **Take bug report** on a connected ADB Device: in its tab next to the Logcat panel, and in the Devices dock row's menu. It runs `bugreportz -p` on the phone, shows its progress (it takes one to several minutes), downloads the zip to the Download folder as a Transfer, then opens it as an Archive (ADR-0028) in a new Static Log Space named after it, with the main text file ticked.
- It can be cancelled while it runs, and one Device takes one at a time.
- A phone too old for `bugreportz` (before Android 7) is refused with that reason.
- Through an SSH Device (`adb-server`, if built first) it works the same: the zip comes through that machine's adb server.

Out of scope: reading `dumpsys` sections as their own columns or Log Formats; bug reports taken on the phone itself (Developer options › Take bug report) and shared by the user, which are already opened as Archives; Firebase or Play Console reports.

Depends on `adb-logcat` and `adb-files` (sync pull, Transfers). Independent of `adb-server` and `adb-wifi`.

## Domain changes

- **Device** (ADB tab): offers Take bug report.

## Capabilities

### New Capabilities
(none)

### Modified Capabilities
- `adb-device`: new requirement "Taking a bug report".

## Impact

- `crates/log_core/src/adb/`: `bugreportz -p` over shell v2, its `BEGIN:`, `PROGRESS:`, `OK:`, `FAIL:` lines.
- `crates/log_nsh/src/devices/adb_tab.rs`, `devices/dock.rs` (menu), `devices/xfer.rs` (the Transfer), the archive opening path.
- Tests: fake server script of a `bugreportz -p` run, a failure and a cancel; `tests/devices_adb.rs`.
- `CONTEXT.md` (**Device**).
