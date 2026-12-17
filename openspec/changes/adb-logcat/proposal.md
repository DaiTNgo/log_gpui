## Why

A Device can be saved with the Connection Type ADB, but nothing reads it: `device::Kind::Adb` has no `Remote`, `Kind::built()` is true only for SSH, and Add Device shows ADB greyed "not built yet" (ticket `.scratch/devices-review/issues/04`). So an Android phone, tablet, TV box or emulator cannot be read at all.

The user's own description of the feature (the "OpenLog" spec, 2026-12-16) asks first for one thing: plug a phone in and read its Logcat, with the app's filters, and never lose lines when the app or the cable restarts. Nearly everything else that description lists (level, tag and regex filters, hiding noisy tags, stack traces kept together, highlights, bookmarks, several devices on one timeline, MCP) is already what a Live Log Space does once Logcat lines arrive with their columns.

This change was split out of `adb-device` (2026-12-17): it carries reaching a device and reading its Logcat. Device Files, Transfers, APK install and the Device Shell stay in `adb-files`, which comes after.

## What Changes

- **Plug in and read, in one step.** The Open picker gets an "Android devices" part listing, live, the devices the adb server sees. "Follow logcat" on one reuses the saved ADB Device with that serial (or saves one named after the model), connects it and follows its Logcat into a Live Log Space named after it. A device waiting for USB debugging to be allowed says so on its row and becomes followable when the user taps Allow on the phone.
- **The app is chosen on the Logcat, not in Device Settings.** Wherever a Logcat is followed (the picker row, the ADB Device tab, Edit… in Sources), an App field with suggestions from the packages installed on the device picks the one app to read. Device Settings keeps only the default for new Logcats.
- **The adb server, not a new USB stack.** The app talks to the adb server already running on this computer (the one Android Studio uses) over its local protocol, and runs the `adb` program only to start a server when none answers and to pair. It finds `adb` under the Android SDK, on PATH, or where a new setting, **ADB program**, points. It never stops or restarts a server it did not start, and does not ship its own `adb`.
- **Logcat lines as columns.** Each line keeps its own time (with its year, on the device's clock), level, tag (MODULE), process id and thread id, read with the built-in "logcat" Log Format. One app is read by its uid, so lines keep coming across a crash and relaunch.
- **Never lose lines.** The first read takes what the device's buffers hold (up to the Live Window). Unplugging, losing Wi-Fi, the device going offline or the adb server restarting turn the Device to "Connection lost" and back by itself; Logcat goes on from the time of its last line, with a Break, and shows no line twice.
- **The ADB Device tab.** Connecting an ADB Device opens its tab on what to read (as for Serial, Telnet and Browser): the Logcat with its buffers and app, and a command box for a Remote Command (`pixel-7$ dumpsys battery`), each to Follow. No Device Files or Device Shell yet (`adb-files`).
- **Terminal and Android commands.** In a Live Log Space that follows an ADB Device, the Terminal's `!` and Terminal Commands run on the device through `adb shell`, with stdout and stderr apart and the exit status. Saving the first ADB Device also makes a Command Set "Android", limited to ADB Devices and editable like any other: `/app-restart`, `/app-stop`, `/logcat-clear`.
- **Device Settings for ADB.** The devices adb sees (a click fills serial and name), address and port for Wi-Fi, "Pair with code…", Logcat buffers and the default app.

Out of scope: Device Files, Transfers, APK install and Device Shell (`adb-files`); a process name column (ADR-0007: logcat writes only the ids); a bundled `adb`; reaching an adb server on another machine through an SSH Device (a later `adb-over-ssh`, once Devices can be linked to the same machine); Serial and Telnet.

## Domain changes

- **Logcat**: "Each line keeps its own time, level, tag and process" becomes "Each line keeps its own time (with its year, on the Device's clock), level, tag, process id and thread id". A Logcat is a source of a Live Log Space like a Remote Command, reads one app when it has one, and goes on from the time of its last line after a lost connection.
- **Device**: over ADB it keeps the device's serial, its address and port for Wi-Fi, and the default Logcat buffers and app.
- **Connect** (ADB part): until `adb-files`, an ADB Device's tab shows what to read (Logcat, a command), as Serial, Telnet and Browser do.
- New ADR `0033-adb-goes-through-the-local-adb-server.md`.

## Capabilities

### New Capabilities
- `adb-device`: the adb server and program, the ADB program setting, which device a Device is, connecting and the states adb reports, pairing, losing and finding a device again, Android devices in the Open picker, the ADB Device tab before Device Files, the Terminal and Remote Commands over ADB, the Android Command Set.
- `logcat`: following a Logcat, its buffers and app, its lines as columns, the device's clock, first read and going on after a lost connection, Pause.

### Modified Capabilities
- `device-connection`: "Device ADB" says what is built; "Chọn thứ để đọc ở Device không có Device Files" covers ADB until `adb-files`.

## Impact

- `crates/log_core/src/adb/` (new): the adb server protocol client (host services, device list and its changes, transport, shell protocol v2 with a v1 fallback), finding and starting the `adb` program, pairing. The server address is a parameter.
- `crates/log_core/src/live/command.rs`, `live/supervisor.rs`, `live/resume.rs`, `remote/command.rs`: the Remote Command source over a transport that SSH and ADB both give; a Logcat preset with Resume By Time.
- `crates/log_core/src/log_format.rs`, `parser/text.rs`, `parser/time.rs`: logcat lines with a year and zone.
- `crates/log_nsh/src/device/`: `adb.rs` (new, `AdbRemote`), `remote.rs` (routed by Connection Type, `Follow::Logcat`, `discover`, `packages`), `mod.rs` (`built()`, Logcat defaults), `store.rs`, `fake.rs`.
- `crates/log_nsh/src/devices/`: `settings.rs`, `tab.rs` (the what-to-read panel for ADB).
- `crates/log_nsh/src/live/picker.rs` (Android devices), `live/`, `saved.rs` (Logcat source, its Edit…), `commands/` (the Android Command Set), `prefs.rs`, `settings.rs` (ADB program).
- New tests: log_core against a fake adb server; `crates/log_nsh/tests/devices_adb.rs`, `logcat.rs` with `FakeRemote`; env-gated tests on an emulator.
- `CONTEXT.md` (**Logcat**, **Device**, **Connect**), `docs/adr/0033-…`.
