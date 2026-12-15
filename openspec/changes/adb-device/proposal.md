## Why

A Device can be saved with the Connection Type ADB, and Device Settings keeps its serial, address and port, but nothing reads it: `device::Kind::Adb` has no `Remote`, `Device::supported()` is true only for SSH, and the Device tab shows "Reading logcat and files over ADB is not built yet" (`devices/tab.rs` `unsupported`; ticket `.scratch/devices-review/issues/04`). So an Android phone, tablet, TV box or emulator cannot be read at all: no Logcat, no Device Files, no Transfer, no Device Shell, no Terminal. The user chose to build ADB first, in its own change; Serial and Telnet come later, each in a change of its own.

## What Changes

- **ADB Devices connect.** A double click on an ADB Device Connects it, as for SSH: the Device's tab opens with Device Files beside a Device Shell (`adb shell`). Connecting shows its steps ("Found Pixel 7 over USB"), waits while the device asks the user to allow USB debugging, and says plainly what to do for the other states adb reports (offline, no permissions, not paired).
- **Over USB or Wi-Fi.** A Device is found by its serial (USB, an emulator, or Wireless debugging found by adb itself), or by address and port over Wi-Fi. Device Settings lists the devices adb sees, to fill the serial with one click, and keeps "Pair with code…" for Wireless debugging (Android 11 and later). When both a serial and an address are saved, the app checks that the device it reached is the one saved.
- **The adb server, not a new USB stack.** The app talks to the adb server that runs on this computer (the one Android Studio and the `adb` program use) over its documented local protocol. It runs the `adb` program only to start that server when none runs and to pair. It finds `adb` on PATH, under the Android SDK (`ANDROID_HOME`, `ANDROID_SDK_ROOT`, the usual SDK folder of macOS, Windows and Linux), or where a new setting, **ADB program** (Settings › Live & remote), points. It never restarts a server that another tool started.
- **Logcat.** Device Files of an ADB Device lists `logcat` first. Following it adds a Logcat to a Live Log Space: read live from the buffers ticked in Device Settings (main, system, crash by default; events and radio offered), optionally only one app. Each line keeps its own time (with its year, on the device's clock), level, tag, process id and thread id, as columns of the built-in logcat Log Format. The first read takes what the buffers hold, up to the Live Window; after the device was unplugged or the connection dropped, Logcat goes on from the time of its last line, with a Break, and drops the lines it already has.
- **Device Files, Transfers, APK.** ADB Device Files lists folders with sizes and times (from `/sdcard/`), follows files live, makes folders and deletes; Upload and Download are `adb push` and `adb pull` with progress in the Transfers panel; "Install APK…" installs one or more APKs, also as Transfers. Live Globs work over ADB as over SSH.
- **Device Shell and Terminal.** The Device Shell is an interactive `adb shell` that follows the size of its pane. In a Live Log Space that follows an ADB Device, the Terminal's `!` and Terminal Commands run through `adb shell`, with stdout and stderr apart and the exit status. A Remote Command typed on an ADB Device (`pixel-7$ dumpsys battery`) is read live as over SSH.
- **Reconnects by itself.** Unplugging a phone or losing Wi-Fi turns the Device to "Connection lost"; when adb sees it again, the Device, its Logcat and its followed files carry on, each with a Break.
- **Out of scope:** Serial and Telnet Devices (still "not built yet"), Rotated Files, Starting Time, Load more and Open in full over ADB, Device Files following the Device Shell's folder over ADB, a process name column (logcat writes only the ids), Android older than 7 beyond a basic Logcat (see design), split APKs and app bundles, `adb tcpip`, screen capture and every other adb feature.

## Domain changes

- **Logcat**: "Each line keeps its own time, level, tag and process" becomes "Each line keeps its own time (with its year, on the Device's clock), level, tag, process id and thread id". A Logcat is a source of a Live Log Space like a Remote Command, and it goes on from the time of its last line after a lost connection.
- **Device**: over ADB it keeps the device's serial, its address and port for Wi-Fi, and the Logcat buffers and app to read.
- **Device Shell**: over SSH only, Device Files follow the Shell's folder (already written so; stays so).
- **Remote File**: over ADB it has no Rotated Files, Starting Time, Load more or Open in full; a Remote Copy and a Download still read it whole.
- A new ADR: "ADB goes through the local adb server's protocol; the `adb` program only starts the server and pairs."

## Capabilities

### New Capabilities
- `adb-device`: finding `adb` and its server, finding and reaching a device over USB or Wi-Fi, the states adb reports, reconnecting, Device Files, Transfers and APK install, Device Shell, the Terminal and Remote Commands over ADB, the ADB program setting.
- `logcat`: the Logcat row, buffers and one app, how lines become columns, the Device's clock, first read and going on after a lost connection, Pause, changing what a Logcat reads.

### Modified Capabilities
- `device-connection`: "Device ADB" says what is now built and drops what is not (Test, the separate USB list).

## Impact

- `crates/log_core/src/adb/` (new): the client of the adb server's protocol (host services, device list and its changes, transport, `sync:` for files, shell protocol v2 with a v1 fallback, streamed APK install), finding and starting the `adb` program.
- `crates/log_core/src/live/command.rs`, `live/supervisor.rs`, `live/resume.rs`, `remote/command.rs`: the Remote Command source runs over a transport that SSH and ADB both give; a Logcat preset with its own Resume By Time.
- `crates/log_core/src/log_format.rs`, `parser/text.rs`, `parser/time.rs`: logcat lines with a year (and a zone) read by the built-in format and by Auto-detect.
- `crates/log_nsh/src/device/` : `adb.rs` (new, `AdbRemote`), `remote.rs` (`Remote` routed by Connection Type; `Follow::Logcat`; `install`, `discover`), `mod.rs` (`supported()`, Logcat fields), `store.rs` (`devices.json`), `fake.rs` (`FakeRemote` for ADB tests).
- `crates/log_nsh/src/devices/`: `settings.rs` (devices adb sees, Pair with code…, Logcat), `files.rs` (Logcat row, Install APK…), `tab.rs` (no `unsupported` for ADB), `mod.rs` (connect steps and states).
- `crates/log_nsh/src/live/`, `saved.rs`: the Logcat source, its label, its Edit…, saving it with the Log Space.
- `crates/log_nsh/src/prefs.rs`, `settings.rs`: ADB program (a path setting).
- New tests: `crates/log_core` (protocol against a fake adb server, logcat lines, resume), `crates/log_nsh/tests/devices_adb.rs` and `logcat.rs` with `FakeRemote`; env-gated tests against a real emulator or phone.
- `CONTEXT.md` (**Logcat**, **Device**, **Remote File**) and `docs/adr/0026-…`.
