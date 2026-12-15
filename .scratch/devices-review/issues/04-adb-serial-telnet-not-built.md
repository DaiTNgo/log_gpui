# 04: ADB, Serial and Telnet Devices cannot connect

**Status:** ready-for-human (OpenSpec `adb-device` being written; Serial and Telnet later)

**Blocked by:** None

## What happens

`device::Kind` has `Ssh`, `Adb`, `Serial`, `Telnet`, and Device Settings saves what each needs (`adb_serial`, `serial_port`, `baud`, `log_command`). But the only `Remote` is `SshRemote`: `connect` fails with "Not an SSH Device" when there is no `server_id`, and the Device tab shows `devices/tab.rs` `unsupported`: "… is not built yet. This Device is saved: its Settings can be edited."

So none of these exist yet: Logcat (buffers, one app), ADB Device Files, `adb push`/`pull`, APK install, `adb shell`; Serial Stream (port settings, time of arrival); Telnet sign-in + Log Command.

## To decide

- Which type first, and whether this is an OpenSpec change (likely: it is a new `Remote` per type, plus Device Files and Shell behaviour per CONTEXT.md **Connection Type**, **Logcat**, **Serial Stream**, **Log Command**).
- Until then, should Add Device still offer the three types? Today a user can make one and only then find it does nothing.

## Comments

2026-12-14: the user chose to write an OpenSpec change, ADB first: `openspec/changes/adb-device/`. Serial and Telnet get their own changes later.
