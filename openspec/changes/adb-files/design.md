## Context

The second half of the former `adb-device` change; `adb-logcat` is the first and must be done before this one. After `adb-logcat` there is: a client of the adb server (`log_core/src/adb/`: wire, devices, transport, shell v2 without PTY, packages), `AdbTransport` under the shared Remote Command source, `AdbRemote` with `connect`, `exec`, `follow` for Logcat and commands, `discover`, `packages`; its `list`, `upload`, `read_file`, `shell` answer "comes with Device Files". The ADB Device tab shows the what-to-read panel.

Device Files, Transfers and the Device Shell already exist for SSH (`devices/files.rs`, `devices/tab.rs`, Transfers panel); this change fills the same `Remote` methods over ADB.

## Goals / Non-Goals

**Goals:**
- An ADB Device's tab is the SSH one: Device Files (Logcat first) beside a Device Shell, Transfers with progress, plus Install APK….
- No name in Files is ever run as a command.
- The device's own refusal is shown in its words, with a hint when a phone maker's setting is the cause.

**Non-Goals:**
- Rotated Files, Starting Time, Load more and Open in full over ADB (they need SFTP's byte offsets).
- Device Files following the Device Shell's folder over ADB.
- Rename in Device Files (no `Remote` has it yet; its own change for both).
- Split APKs, `.aab`, `adb tcpip`, `adb reverse`/`forward`, screen capture, `bugreport`, root, sideload.

## Decisions

### 1. Device Files over ADB

- **List:** `sync:` LIST, or LIS2 where the device has `ls_v2` (sizes over 4 GB). A symlink to a folder (`/sdcard`) is shown and opened as a folder (STAT of its target). Files start in `/sdcard/`.
- **Logcat row:** first in every folder, not a file of the device: "logcat · main, system, crash" with the App field of `adb-logcat` (decision 10 there). Ticking it and pressing Follow follows a Logcat; Open a copy is not offered. Its ⋯ menu: Follow in a Log Space, Logcat settings… (Device Settings at Logcat).
- **Not allowed:** LIST answers an unreadable folder with nothing, and so does it for an empty folder under `/sdcard` (FUSE: no `.`/`..` either) and for a missing one; STAT of `/data` looks like any folder (spike). So when a folder lists nothing the app runs `test -r '<dir>' && test -x '<dir>'` and, if that fails, says "pixel-7 does not let adb read /data/". STAT is lstat: a folder is STATed as `<dir>/` and a link's target as `<dir>/<name>/`; LIST (v1) drops symlinks and wraps sizes at 4 GiB, so LIS2 is used wherever the device has `ls_v2`.
- **New folder / Delete:** `shell,v2,raw:` with `mkdir -p -- '<path>'`, `rm -f -- '<path>'`, `rmdir -- '<path>'`. Paths single-quoted with `'` written as `'\''` (`shell_quote`). stderr is the error shown.
- **Follow a file:** `AdbFileSource` (not the Remote Command source: it cannot keep byte offsets), shown as the file `pixel-7:/sdcard/app/log.txt`. The first read is one command, `s=$(wc -c < 'P'); echo $s; head -c $s 'P' | tail -n <Live Window>` (a bare `tail -n N` gives no offset to resume from; the cost is reading a very large file once, on first open), then `tail -c +<offset+1> -F 'P'`. After a lost connection it compares `wc -c` with the offset (`tail -c +N -F` with N past the end follows from the end, so it must be checked) and goes on from the byte it reached when the file is at least that long, else from its start in a new Generation with a `Truncated` Break. toybox reports `file truncated` and `following new file` on stderr: each is a Break and resets the offset. Old toybox/busybox without `-F`: `tail -f`, and a replaced file then needs Restart.
- **Live Globs:** made by log_nsh from `list` and `follow`, unchanged.

### 2. Transfers and APK install

- **Upload:** `sync:` SEND `<path>,0644`, 64 KiB DATA chunks counted for progress, DONE with the file's time. **Download, Open a copy:** `sync:` RECV through `Remote::read_file`; `download()` already writes a `.part` and renames. Cancel closes the socket.
- **Install APK…:** a Files toolbar icon on ADB Devices only, picking one or more `.apk`. Each is a Transfer "Install shop.apk" whose progress is the bytes sent, through `exec:cmd package install -r -S <size>` (or `abb_exec:package install`), ending "Installed" or the device's reason. Android 6 and older: SEND to `/data/local/tmp/`, `pm install -r`, then delete it. `Remote::install(d, local, progress) -> Result<String, String>` with a default that says the Device cannot install.
- **Hints for reasons a setting causes**, after the reason, from a small table filled by the `adb-logcat` spike and this one's: `INSTALL_FAILED_USER_RESTRICTED` "On Xiaomi, turn on Developer options › Install via USB"; `INSTALL_FAILED_VERSION_DOWNGRADE` "A newer version is installed: uninstall it first"; `INSTALL_FAILED_UPDATE_INCOMPATIBLE` "Signed with another key: uninstall it first". Only reasons the device gives; nothing guessed from the model.
- Dropping an `.apk` on Files uploads it like any file. Over MCP, Install is a Transfer: "Allow devices" and "Agents may use this Device", like Upload.

### 3. Device Shell

`shell,v2,pty,TERM=xterm-256color:` with no command: the device's login shell in a PTY. `ShellIn::Data` is a stdin packet, `ShellIn::Resize(cols, rows)` a window size packet, `ShellIn::Close` closes stdin. Without shell v2: `shell:`, fixed size. `shell_cwd` returns `None`.

### 4. The tab

`devices/tab.rs` drops the ADB what-to-read panel of `adb-logcat` and shows Files beside the Shell, as for SSH; Connect's steps print in the Shell, as SSH's do.

## Risks / Trade-offs

- **[`tail -F` missing or different in old toybox/busybox]** → spike checks; fallback `tail -f`.
- **[`/sdcard` scoped storage]** apps' own folders under `Android/data/` are unreadable to adb on Android 11+ for many apps → the "does not let adb read" sentence; `run-as` is out of scope.
- **[Large transfers over Wi-Fi]** slow → progress and speed shown; nothing else.

## Migration Plan

Nothing saved changes. Rollback: ADB tabs show the what-to-read panel of `adb-logcat` again.
