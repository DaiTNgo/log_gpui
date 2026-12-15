## 1. Spike and records

- [ ] 1.1 Throwaway spike (`crates/log_core/examples/adb_spike.rs`, deleted after) against an emulator and one USB phone, through the running adb server: `host:version`, `host:devices-l`, `host:track-devices-l` (plug, unplug, unauthorized, offline), `host:transport:<serial>`, `host-serial:<serial>:features`, `shell,v2,raw:` (stdout, stderr, exit packets), `shell,v2,pty,TERM=xterm-256color:` with a window size packet, `sync:` LIST/LIS2/STAT/SEND/RECV, `exec:cmd package install -S`. Save the raw bytes of each exchange under `crates/log_core/src/adb/testdata/` for the fake server; write what was learned in design.md under "Spike results"
- [ ] 1.2 On Android 7, 10 and 14 (emulators are enough): the exact line layout of `logcat -v threadtime -v year -v zone`; whether `-T <seconds>.<nanos>` and `--uid` are accepted and from which version; `cmd package list packages -U`; toybox `tail -F` and `tail -c +N -F`. Save sample lines to `crates/log_core/src/parser/testdata/logcat_year_zone.txt`; write the versions in design.md (decision 7)
- [ ] 1.3 Try the `adb_client` crate in the same spike: if it covers shell v2 with window size, `track-devices-l`, `sync` with progress and streamed install with no USB stack pulled in, note it in design.md decision 1 and use it in section 2; else section 2 is written as planned
- [ ] 1.4 Write `docs/adr/0026-adb-goes-through-the-local-adb-server.md` (decisions 1 and 3); edit `CONTEXT.md`: **Logcat** (year, device's clock, pid and tid, goes on from its last line), **Device** (what ADB keeps), **Remote File** (no Rotated Files, Starting Time, Load more, Open in full over ADB)

## 2. adb client in log_core

- [ ] 2.1 `crates/log_core/src/adb/mod.rs`, `wire.rs`: connect to the server (`ANDROID_ADB_SERVER_PORT`, `ADB_SERVER_SOCKET`, else `127.0.0.1:5037`), send a service, read `OKAY`/`FAIL`, `host:version`. `crates/log_core/tests/adb_fake_server.rs`: a fake adb server on a free port that answers from scripts and the 1.1 recordings; tests for OKAY, FAIL with its message, a server that is not there
- [ ] 2.2 `adb/devices.rs`: parse `host:devices-l` (serial, state incl. `no permissions …`, model, product, transport id, mDNS names) into `Found`; `track()` as a stream of lists; unit tests on recorded lines
- [ ] 2.3 `adb/program.rs`: find the program (decision 2: setting, `ANDROID_HOME`, `ANDROID_SDK_ROOT`, SDK folders per OS, Homebrew, PATH), `adb version`, `adb start-server` only when nothing answers, `adb pair`; `CREATE_NO_WINDOW` on Windows; the version compare of decision 3; unit tests of the search order with a fake file tree
- [ ] 2.4 `adb/transport.rs`: pick the transport of a Device (decision 4: serial, mDNS name, `host:connect`, `getprop ro.serialno` check, the one-device case); `features`; fake-server tests for each case, the wrong-phone refusal included
- [ ] 2.5 `adb/shell.rs`: shell protocol v2 packets (stdin, stdout, stderr, exit, close stdin, window size) as `ExecEvent`s and a shell handle; v1 fallback (`shell:`, `exec:`) when the device lacks `shell_v2`; fake-server tests for both
- [ ] 2.6 `adb/sync.rs`: LIST/LIS2, STAT, SEND with progress and mtime, RECV with progress; an unreadable folder told apart from an empty one; fake-server tests incl. a file over 4 GB in LIS2 and a FAIL mid-transfer
- [ ] 2.7 `adb/install.rs`: streamed install (`exec:cmd package install -r -S`, or `abb_exec:` when the device has it) with progress and the device's answer; the push + `pm install` + delete fallback; fake-server tests for Success and `INSTALL_FAILED_…`

## 3. One Remote Command source for SSH and ADB

- [ ] 3.1 `crates/log_core/src/live/supervisor.rs`, `live/command.rs`: put connect, `exec_stream`, `is_closed` and ending a run behind a trait; `SshTransport` wraps `RemoteHub`/`RemoteSession` with no change of behaviour. Run only the existing tests of `live::command` and `live::supervisor` (and `remote::command`) and keep them green before going on
- [ ] 3.2 `AdbTransport` (`crates/log_core/src/adb/live.rs`): "connected" is the transport being `device`, lost from `track()`, `exec_stream` over `shell,v2,raw:`, ending a run closes its socket; tests with the fake server: a Run, an exit, a lost device and its Break, back again
- [ ] 3.3 `crates/log_core/src/remote/command.rs`, `live/resume.rs`: `PresetFields::Logcat { buffers, package, lines }`, its command (decision 7), Resume By Time with `-T <seconds>.<nanos>` from a line's time and zone, Restart on exit always on; the `--pid` fallback re-run when the app's process changes; the Android 6 form with no resume. Unit tests: rendered commands, the boundary drop on lines with the same time, the clock-went-back case, from the 1.2 sample lines
- [ ] 3.4 Following a file over ADB: `tail -n <window> -F` and the `tail -c +<offset+1> -F` resume or a `Truncated` Break (decision 9); fake-server tests

## 4. Logcat lines

- [ ] 4.1 `crates/log_core/src/log_format.rs` tests: the built-in "logcat" template reads the 1.2 sample lines (TIMESTAMP with year and zone, pid, tid, LEVEL, MODULE, MESSAGE) and leaves `--------- beginning of …` to Auto-detect; fix the template in `crates/log_nsh/src/formats.rs` only if a sample fails
- [ ] 4.2 `crates/log_core/src/parser/text.rs` `RE_LOGCAT`/`may_be_logcat` and `parser/time.rs`: Auto-detect reads `2026-12-15 10:07:10.123 +0700  4321  4398 E Tag: msg` as logcat with its real year; tests next to the present logcat tests, the old form unchanged

## 5. AdbRemote in log_nsh

- [ ] 5.1 `crates/log_nsh/src/device/remote.rs`, `mod.rs`: the default `remote()` routes by `Kind` (SSH to `SshRemote`, ADB to `AdbRemote`, Serial and Telnet answer "not built yet"); `Device::supported()` true for ADB; `Follow::Logcat(LogcatSpec)`; `Remote::install` and `Remote::discover` with defaults. Every `match` on `Follow` gets the new arm (`live/ui.rs`, `live/held.rs`, `live/picker.rs`, `device/fake.rs`)
- [ ] 5.2 `crates/log_nsh/src/device/adb.rs` `connect`/`disconnect`: the steps and the per-state words of decision 5, waiting while unauthorized, `Ready` with the round trip, the device's clock and Android version read once
- [ ] 5.3 `adb.rs` `list`, `mkdir`, `delete` (quoted with `shell_quote`), `upload`, `read_file`, `install`, `discover`
- [ ] 5.4 `adb.rs` `shell` (window size on `ShellIn::Resize`), `shell_cwd` (None), `exec` (stdout/stderr apart, exit status; v1: mixed, None)
- [ ] 5.5 `adb.rs` `follow`/`follow_from`: `Follow::Logcat` and `Follow::Command` through 3.2/3.3, `Follow::File` through 3.4; the Logcat named `<device>:logcat` (`· <package>`), its command in its tooltip
- [ ] 5.6 `crates/log_nsh/src/devices/mod.rs`: an ADB Device lost and found from `track()` turns Lost and back On by itself (decision 6), Files listed again; Wi-Fi uses the SSH backoff and its five-minute limit

## 6. Model and UI

- [ ] 6.1 `crates/log_nsh/src/device/mod.rs`, `store.rs`: `logcat_buffers`, `logcat_package` on `Device` and `Extra` (`serde(default)`); test that an older `devices.json` reads
- [ ] 6.2 `crates/log_nsh/src/devices/settings.rs` ADB: the live list of devices adb sees (click fills serial and the new-device name), the port note, "Pair with code…" (address and port, code, result; the version question of decision 3), the Logcat section (buffers, at least one; app)
- [ ] 6.3 `crates/log_nsh/src/devices/files.rs`: the Logcat row first in every folder with its ⋯ menu (no Open a copy), "Install APK…" on the toolbar for ADB only (Transfers "Install <name>"), "does not let adb read" for an unreadable folder; no Rotated Files, Starting Time, Load more or Open in full on files followed over ADB
- [ ] 6.4 `crates/log_nsh/src/devices/tab.rs`: `unsupported` only for Serial and Telnet; status bar "Connected · USB · 4 ms" (Wi-Fi, Emulator)
- [ ] 6.5 `crates/log_nsh/src/live/picker.rs`: `pixel-7:logcat` and the Logcat row in the Open picker on an ADB Device; `pixel-7$ <command>` over ADB
- [ ] 6.6 `crates/log_nsh/src/saved.rs`: `SourceSpec::Logcat { device, buffers, package }`, saved and followed again on open; the Logcat's Log Format choice set to the built-in "logcat" when followed; Edit… of a Logcat (buffers, app) in place with its Break
- [ ] 6.7 Connection Details: the device's clock difference over 5 s, "Logcat times have no year on this device", "gives no exit status" for devices without shell v2
- [ ] 6.8 `crates/log_nsh/src/prefs.rs`, `settings.rs`: `Kind::Path` and ADB program (Live & remote, group "ADB") with "Choose…" and the "Found … · server … running" line; `adb::program` reads it

## 7. Tests with FakeRemote

- [ ] 7.1 `crates/log_nsh/src/device/fake.rs`: `Follow::Logcat` (grown with `grow("logcat", …)`, lost with `lose("logcat")`), scripted connect steps per Device (unauthorized then allowed, offline, not seen), scripted `discover` lists, `install` with progress and a scripted answer
- [ ] 7.2 `crates/log_nsh/tests/devices_adb.rs`: double click connects an ADB Device and shows Files beside the Shell; the unauthorized step then Ready with no press; "not plugged in" fails with its words; Files starts at `/sdcard/` with `logcat` first; an unreadable folder's sentence; Install APK… Transfer ends "Installed" and a refused one shows the reason; Settings' found list fills serial and name; the `unsupported` card stays for Serial
- [ ] 7.3 `crates/log_nsh/tests/logcat.rs`: following `logcat` makes the Live Log Space "pixel-7" read with the logcat format (TIMESTAMP, LEVEL, MODULE, pid, tid, MESSAGE); a lost Logcat shows its Break and goes on; Edit… adds events with its Break; the Log Space saved and opened again follows the same Logcat; the Terminal's `!` on an ADB Device runs through `exec` and counts the lines it caused
- [ ] 7.4 Run only the tests above and the ones of 3.1 (`cargo test --test devices_adb`, `--test logcat`, log_core's `--test adb_fake_server` and the named unit tests); nothing else, no build
- [ ] 7.5 Env-gated tests against a real device or emulator (`LOG_ADB_SERIAL=emulator-5554`, skipped when unset, as the sshd tests): connect, list `/sdcard/`, push and pull a file, a Logcat line written with `log -t LOGNSH hello` comes back with its tag, `exec` exit status

## 8. Manual check on a real device

- [ ] 8.1 macOS, a phone over USB: first time ever (allow USB debugging while connecting), Files, push/pull a 200 MB file with progress, Install APK… over an installed app, Device Shell with `top` while resizing, Terminal `!am start …` and its "N new lines", Logcat of one app across a crash and relaunch, unplug 30 s and plug back (Break, no repeated lines)
- [ ] 8.2 macOS, Wireless debugging: Pair with code…, Connect by serial only (mDNS), turn Wi-Fi off and on, change the Wireless debugging port
- [ ] 8.3 Emulator next to a running Android Studio: the app uses its server, Android Studio keeps its devices; `adb kill-server` in a terminal, both come back
- [ ] 8.4 Windows 11: `adb.exe` found under `%LOCALAPPDATA%`, no console window flashes, a phone over USB (or over Wi-Fi from the Cloud PC if one is reachable); note what the Cloud PC can and cannot reach in design.md
- [ ] 8.5 Linux if at hand: a phone with no udev rule shows the "no permissions" words
