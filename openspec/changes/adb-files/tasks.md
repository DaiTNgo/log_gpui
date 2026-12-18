## 0. Before

- [x] 0.1 `adb-logcat` is done (its client, `AdbRemote`, `AdbTransport` and tests are in place)

## 1. Spike

- [x] 1.1 Extend the `adb-logcat` spike (or a new throwaway `crates/log_core/examples/adb_files_spike.rs`, deleted after): `sync:` LIST/LIS2/STAT/SEND/RECV, `shell,v2,pty,TERM=xterm-256color:` with a window size packet, `exec:cmd package install -S`; toybox `tail -F` and `tail -c +N -F` on Android 7, 10, 14; save raw bytes under `crates/log_core/src/adb/testdata/`; install refusal reasons met, for the hint table (design decision 2)

## 2. adb client in log_core

- [x] 2.1 `adb/sync.rs`: LIST/LIS2, STAT, SEND with progress and mtime, RECV with progress; an unreadable folder told apart from an empty one; fake-server tests incl. a file over 4 GB in LIS2 and a FAIL mid-transfer
- [x] 2.2 `adb/install.rs`: streamed install (`exec:cmd package install -r -S`, or `abb_exec:`) with progress and the device's answer; the push + `pm install` + delete fallback; fake-server tests for Success and `INSTALL_FAILED_…`
- [x] 2.3 `adb/shell.rs`: PTY shell and window size packets; fake-server test
- [x] 2.4 `adb/live.rs`: following a file with `tail -n <window> -F` and the `tail -c +<offset+1> -F` resume or a `Truncated` Break; fake-server tests

## 3. AdbRemote

- [x] 3.1 `crates/log_nsh/src/device/adb.rs`: `list`, `mkdir`, `delete` (quoted with `shell_quote`), `upload`, `read_file`, `install`; `Remote::install` with a default in `remote.rs`
- [x] 3.2 `adb.rs` `shell` (window size on `ShellIn::Resize`), `shell_cwd` (None); `follow` of `Follow::File` through 2.4

## 4. UI

- [x] 4.1 `crates/log_nsh/src/devices/tab.rs`: ADB shows Files beside the Shell like SSH; the what-to-read panel of `adb-logcat` goes for ADB; Connect's steps in the Shell
- [x] 4.2 `crates/log_nsh/src/devices/files.rs`: the Logcat row first in every folder with its App field and ⋯ menu (no Open a copy); "Install APK…" on the toolbar for ADB only (Transfers "Install <name>", hint after a known reason); "does not let adb read" for an unreadable folder; no Rotated Files, Starting Time, Load more or Open in full on files followed over ADB

## 5. Tests

- [x] 5.1 `crates/log_nsh/src/device/fake.rs`: scripted `install` with progress and an answer
- [x] 5.2 `crates/log_nsh/tests/devices_adb.rs`: connected ADB tab shows Files beside the Shell; Files starts at `/sdcard/` with `logcat` first; an unreadable folder's sentence; a name with a quote deletes only that file; Install APK… ends "Installed", a refused one shows the reason and its hint
- [x] 5.3 Run only the tests above and log_core's `--test adb_fake_server`; nothing else, no build
- [x] 5.4 Env-gated tests on an emulator (`LOG_ADB_SERIAL`): list `/sdcard/`, push and pull a file

## 6. Manual check

- [ ] 6.1 macOS, a phone over USB: Files, push/pull a 200 MB file with progress, Install APK… over an installed app, Device Shell with `top` while resizing, follow an app's log file across unplug and plug back
