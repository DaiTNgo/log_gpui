# 04: ADB, Serial and Telnet Devices cannot connect

**Status:** resolved (Add Device greys unbuilt types); ADB via OpenSpec `adb-logcat`, then `adb-files`

**Blocked by:** None

## What happens

`device::Kind` has `Ssh`, `Adb`, `Serial`, `Telnet`, and Device Settings saves what each needs (`adb_serial`, `serial_port`, `baud`, `log_command`). But the only `Remote` is `SshRemote`: `connect` fails with "Not an SSH Device" when there is no `server_id`, and the Device tab shows `devices/tab.rs` `unsupported`: "… is not built yet. This Device is saved: its Settings can be edited."

So none of these exist yet: Logcat (buffers, one app), ADB Device Files, `adb push`/`pull`, APK install, `adb shell`; Serial Stream (port settings, time of arrival); Telnet sign-in + Log Command.

## To decide

- Which type first, and whether this is an OpenSpec change (likely: it is a new `Remote` per type, plus Device Files and Shell behaviour per CONTEXT.md **Connection Type**, **Logcat**, **Serial Stream**, **Log Command**).
- Until then, should Add Device still offer the three types? Today a user can make one and only then find it does nothing.

## Comments

2026-12-14: the user chose to write an OpenSpec change, ADB first: `openspec/changes/adb-device/`. Serial and Telnet get their own changes later.

2026-12-15, decided by the user: until a type is built, Add Device shows ADB, Serial and Telnet greyed with "not built yet" (seen, not pickable). Devices already saved keep working as today.

2026-12-15: done. `Kind::built()` (`device/mod.rs`, only SSH) is the one source. Device Settings' Connect with (where Add Device lands, on a new SSH Device) shows ADB, Serial and Telnet greyed (`alpha::DISABLED`), not pickable, tooltip "… is not built yet"; a Device saved with one of them keeps its own type pickable. `devices.add` refuses them ("ADB Devices are not built yet"); `devices.edit` keeps a Device's own type but refuses turning it into one not built. Tests: `device::tests::only_ssh_is_built`, `tests/agent_commands.rs` (Devices part). Not run (code + commit only).

2026-12-17: `adb-device` split into `openspec/changes/adb-logcat/` (connect, Logcat, Terminal, Open picker "Android devices") and `openspec/changes/adb-files/` (Device Files, Transfers, APK, Shell). `adb-logcat` makes `Kind::built()` true for ADB.
