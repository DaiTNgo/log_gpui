## Why

`adb-logcat` makes ADB Devices connect and read Logcat, and the Terminal run on them. What an ADB Device still lacks is what CONTEXT.md says every SSH or ADB Device has in its tab: Device Files beside a Device Shell, Transfers, and for Android, installing an APK. Until then an ADB Device's tab shows only a panel of what to read.

This change is the second half of the former `adb-device` change (split 2026-12-17). It depends on `adb-logcat` (its adb client, `AdbRemote`, `AdbTransport`, the Logcat source) and is archived after it.

## What Changes

- **Device Files over ADB.** The ADB Device tab shows Device Files beside a Device Shell, as for SSH, instead of the what-to-read panel. Files start at `/sdcard/`, list folders and files with sizes and times, follow files live, make folders and delete. A folder adb may not read says so instead of showing empty. Live Globs work over ADB as over SSH.
- **Logcat first in Files.** Every folder's first row is the Logcat with what it reads and its App field, followed like a file.
- **Transfers.** Upload and Download are `adb push` and `adb pull` through the adb server, with progress in the Transfers panel.
- **Install APK….** A toolbar icon on ADB Device Files installs one or more APKs, each a Transfer ending "Installed" or the device's reason, with a hint for the reasons a phone maker's setting causes (Xiaomi "Install via USB", for example).
- **Device Shell.** An interactive `adb shell` in a terminal on the device that follows the size of its pane.
- Out of scope: Rotated Files, Starting Time, Load more and Open in full for files followed over ADB; Device Files following the Device Shell's folder; split APKs, `.aab`, `adb tcpip`, `adb reverse`/`forward`, screen capture, `bugreport`, root.

## Domain changes

- **Connect** (ADB part): an ADB Device's tab shows Device Files beside a Device Shell, as SSH's does (the what-to-read panel of `adb-logcat` goes).
- **Remote File**: over ADB it has no Rotated Files, Starting Time, Load more or Open in full; a Remote Copy and a Download still read it whole.
- **Transfer**: over ADB, `adb push`/`adb pull`, and an APK can be installed (already written so in CONTEXT.md).

## Capabilities

### New Capabilities
(none: `adb-device` and `logcat` are added by `adb-logcat`)

### Modified Capabilities
- `adb-device`: adds Device Files, Transfers, Installing an APK and Device Shell over ADB.
- `logcat`: adds the Logcat row in Device Files.
- `device-connection`: "Chọn thứ để đọc ở Device không có Device Files" no longer covers ADB.

## Impact

- `crates/log_core/src/adb/`: `sync.rs` (LIST/LIS2, STAT, SEND, RECV with progress), `install.rs` (streamed install, push + `pm install` fallback), shell v2 PTY and window size in `shell.rs`; following a file with `tail -F` in `adb/live.rs`.
- `crates/log_nsh/src/device/adb.rs`: `list`, `mkdir`, `delete`, `upload`, `read_file`, `install`, `shell`; `remote.rs`: `Remote::install` with a default.
- `crates/log_nsh/src/devices/`: `tab.rs` (Files and Shell for ADB), `files.rs` (Logcat row, Install APK…, unreadable folder).
- Tests: log_core fake-server tests for sync and install; `crates/log_nsh/tests/devices_adb.rs` grows.
