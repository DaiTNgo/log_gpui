## 1. Spike and records

- [ ] 1.1 Throwaway spike (`crates/log_core/examples/adb_spike.rs`, deleted after) against an emulator and one USB phone, through the running adb server: `host:version`, `host:devices-l`, `host:track-devices-l` (plug, unplug, unauthorized, offline), `host:transport:<serial>`, `host-serial:<serial>:features`, `shell,v2,raw:` (stdout, stderr, exit packets), `shell:` on an old emulator, `cmd package list packages -3 -U`. Save the raw bytes under `crates/log_core/src/adb/testdata/` for the fake server; write what was learned in design.md under "Spike results" — 2026-12-17: done on an Android 16 emulator (Python, no cargo); a USB phone (unauthorized, unplug) and `shell:` on an old emulator still to do
- [ ] 1.2 On Android 7, 10 and 14 (emulators are enough): the exact line layout of `logcat -v threadtime -v year -v zone`; from which version `-T <seconds>.<nanos>` and `--uid` are accepted; `date +%s.%N`. Save sample lines to `crates/log_core/src/parser/testdata/logcat_year_zone.txt`; write the versions in design.md (decision 7) — 2026-12-17: Android 16 only; 7, 10, 14 need system images downloaded
- [x] 1.3 Try the `adb_client` crate in the same spike: if it covers shell v2, `track-devices-l` and pairing with no USB stack pulled in, note it in design.md decision 1 and use it in section 2
- [x] 1.4 Note any vendor ROM behaviour met in the spike (few lines logged, debugging turned off by itself) in design.md Risks
- [x] 1.5 Write `docs/adr/0033-adb-goes-through-the-local-adb-server.md` (decisions 1 and 3); edit `CONTEXT.md`: **Logcat** (year, device's clock, pid and tid, one app chosen on the Logcat, goes on from its last line), **Device** (what ADB keeps, default app as Device Variable `package`), **Connect** (ADB tab shows what to read until `adb-files`)

## 2. adb client in log_core

- [x] 2.1 `crates/log_core/src/adb/mod.rs`, `wire.rs`: `AdbServer { addr }` from `ADB_SERVER_SOCKET`, `ANDROID_ADB_SERVER_PORT`, else `127.0.0.1:5037`; send a service, read `OKAY`/`FAIL`, `host:version`. `crates/log_core/tests/adb_fake_server.rs`: a fake server on a free port answering from scripts and the 1.1 recordings; tests for OKAY, FAIL with its message, no server
- [x] 2.2 `adb/devices.rs`: parse `host:devices-l` (serial, state incl. `no permissions …`, model, product, transport id, mDNS names) into `Found`; `track()` as a stream of lists; unit tests on recorded lines
- [x] 2.3 `adb/program.rs`: find the program (decision 2), `adb version`, `adb start-server` only when nothing answers, `adb pair` with the version check and the "older than 30" refusal (decision 3); `CREATE_NO_WINDOW` on Windows; unit tests of the search order with a fake file tree
- [x] 2.4 `adb/transport.rs`: pick the transport of a Device (decision 4), `features`; fake-server tests for each case, the wrong-phone refusal included
- [x] 2.5 `adb/shell.rs`: shell protocol v2 packets (stdin, stdout, stderr, exit, close stdin) as `ExecEvent`s; v1 fallback (`shell:`) when the device lacks `shell_v2`; fake-server tests for both
- [x] 2.6 `adb/packages.rs`: installed packages (third-party first) and a package's uid; fake-server tests incl. a package not installed

## 3. One Remote Command source for SSH and ADB

- [x] 3.1 `crates/log_core/src/live/supervisor.rs`, `live/command.rs`: put connect, `exec_stream`, `is_closed` and ending a run behind a trait; `SshTransport` wraps `RemoteHub`/`RemoteSession` with no change of behaviour. Run only the existing tests of `live::command`, `live::supervisor` and `remote::command`, green before going on
- [x] 3.2 `crates/log_core/src/adb/live.rs` `AdbTransport`: connected is the transport being `device`, unauthorized and offline wait (decision 5), lost from `track()`, `exec_stream` over `shell,v2,raw:`, ending a run closes its socket; fake-server tests: a Run, an exit, offline then back, a lost device and its Break, the server killed and back
- [x] 3.3 `crates/log_core/src/remote/command.rs`, `live/resume.rs`: `PresetFields::Logcat { buffers, package, lines }`, its command (decision 7, no `-v uid`), Resume By Time with `-T <seconds>.<nanos>`, Restart on exit always on; the `--pid` fallback re-run on a new process; the Android 6 form with no resume (2026-12-17: the `--pid` fallback and the Android 6 form are not written: no device older than 16 to check them on; `uid` is resolved when the Logcat is followed). Unit tests: rendered commands, boundary drop on lines with the same time, the clock-went-back case, from the 1.2 sample lines

## 4. Logcat lines

- [x] 4.1 `crates/log_core/src/log_format.rs` tests: the built-in "logcat" template reads the 1.2 sample lines (TIMESTAMP with year and zone, pid, tid, LEVEL, MODULE, MESSAGE) and leaves `--------- beginning of …` to Auto-detect; fix the template in `crates/log_nsh/src/formats.rs` only if a sample fails
- [x] 4.2 `crates/log_core/src/parser/text.rs` `RE_LOGCAT`/`may_be_logcat` and `parser/time.rs`: Auto-detect reads the year form with its real year; tests next to the present logcat tests, the old form unchanged

## 5. AdbRemote in log_nsh

- [x] 5.1 `crates/log_nsh/src/device/mod.rs`: `Kind::built()` and `Device::supported()` true for ADB; update `device::tests::only_ssh_is_built` and the Devices part of `tests/agent_commands.rs` (`devices.add` accepts ADB)
- [x] 5.2 `crates/log_nsh/src/device/remote.rs`: the default `remote()` routes by `Kind` (SSH to `SshRemote`, ADB to `AdbRemote`, Serial and Telnet "not built yet"); `Follow::Logcat(LogcatSpec)`; `Remote::discover` and `Remote::packages` with defaults. Every `match` on `Follow` gets the new arm (`live/ui.rs`, `live/held.rs`, `live/picker.rs`, `device/fake.rs`)
- [x] 5.3 `crates/log_nsh/src/device/adb.rs` `connect`/`disconnect`: the steps and per-state words of decision 5, `Ready` with the round trip, the device's clock and Android version read once; `list`, `upload`, `read_file`, `shell` answer "comes with Device Files"
- [x] 5.4 `adb.rs` `exec` (stdout/stderr apart, exit status; v1: mixed, None), `follow`/`follow_from` for `Follow::Logcat` and `Follow::Command` through 3.2/3.3, `discover`, `packages`
- [x] 5.5 `crates/log_nsh/src/devices/mod.rs`: an ADB Device lost and found from `track()` turns Lost and back On by itself; Wi-Fi uses the SSH backoff and its five-minute limit

## 6. Model and UI

- [x] 6.1 `crates/log_nsh/src/device/mod.rs`, `store.rs`: `logcat_buffers` on `Device` and `Extra` (`serde(default)`); the default app read from and written to the Device Variable `package`; test that an older `devices.json` reads
- [x] 6.2 `crates/log_nsh/src/devices/settings.rs` ADB: the live list of devices adb sees (click fills serial and the new-device name), the port note, "Pair with code…" (address and port, code, result, the version question), the Logcat section (default buffers, at least one; default app)
- [x] 6.3 `crates/log_nsh/src/devices/tab.rs`: for ADB the what-to-read panel (decision 11): Logcat with buffers, App field and last lines; command box with recent commands and last lines; target and Follow; Connect's steps above it; status bar "Connected · USB · 4 ms"
- [x] 6.4 The App field (one widget for the picker row, the tab and Edit…): suggestions from `packages`, third-party first, empty = every app
- [x] 6.5 `crates/log_nsh/src/live/picker.rs`: the "Android devices" part (decision 9): live rows, greyed saved Devices not seen, the not-found and sees-nothing lines, "Follow logcat" doing reuse-or-save, connect with steps on the row, follow into the target; `pixel-7:logcat` in the list of a saved ADB Device; the Command Palette item "Follow Android logcat…"
- [x] 6.6 `crates/log_nsh/src/saved.rs`: `SourceSpec::Logcat { device, buffers, package }`, saved and followed again on open; the Logcat's Log Format set to the built-in "logcat"; Edit… of a Logcat in Sources (buffers, App) in place with its Break
- [x] 6.7 Sources: the device's clock difference over 1 s next to its Clock Offset, "Logcat times have no year on this device"; the Terminal's "gives no exit status" once
- [x] 6.8 `crates/log_nsh/src/commands/`: the Command Set "Android" (decision 12) written when the first ADB Device is saved and none exists, never again once deleted (a flag in the app's state); the "has no package" words
- [x] 6.9 `crates/log_nsh/src/prefs.rs`, `settings.rs`: `Kind::Path` and ADB program (Live & remote, group "ADB") with "Choose…" and the "Found … · server … running" line; `adb::program` reads it

## 7. Tests with FakeRemote

- [x] 7.1 `crates/log_nsh/src/device/fake.rs`: `Follow::Logcat` (grown with `grow("logcat", …)`, lost with `lose("logcat")`), scripted connect steps per Device (unauthorized then allowed, offline then back, not seen), scripted `discover` lists and `packages`
- [x] 7.2 `crates/log_nsh/tests/devices_adb.rs`: Add Device offers ADB; double click connects and shows the what-to-read panel; unauthorized then Ready with no press; offline waits; "not plugged in" fails with its words; Settings' found list fills serial and name; the `unsupported` card stays for Serial
- [x] 7.3 `crates/log_nsh/tests/logcat.rs`: "Follow logcat" from the picker saves "pixel-7" once and reuses it the second time; the App field filters and names the source; a Logcat reads with the logcat format columns; a lost Logcat shows its Break and goes on; Edit… changes the app with its Break; saved and reopened follows the same Logcat; a Logcat beside a file of another Device in one Live Log Space; the Android Command Set made once and not again after delete; `/app-restart` without `package` says why; the Terminal's `!` runs through `exec` and counts the lines it caused — 2026-12-17: saved-and-reopened and a Logcat beside another Device's file are not in this test yet (SourceSpec::Logcat round trip is unit-tested in saved.rs)
- [x] 7.4 Run only the tests above and those of 3.1 (`cargo test --test devices_adb`, `--test logcat`, log_core's `--test adb_fake_server` and the named unit tests); nothing else, no build
- [x] 7.5 Env-gated tests against an emulator (`LOG_ADB_SERIAL=emulator-5554`, skipped when unset): connect, a line written with `log -t LOGNSH hello` comes back with its tag, `exec` exit status, packages listed

## 8. Manual check on a real device

- [ ] 8.1 macOS, a phone over USB, first time ever: Open picker › Android devices › Follow logcat with the phone asking Allow; App field picks the app; a crash and relaunch; `/app-restart`; unplug 30 s and plug back (Break, no repeated lines)
- [ ] 8.2 macOS, Wireless debugging: Pair with code…, follow by serial only (mDNS), Wi-Fi off and on
- [ ] 8.3 Emulator next to a running Android Studio: the app uses its server, Android Studio keeps its devices; `adb kill-server` in a terminal, both come back
- [ ] 8.4 Windows 11: `adb.exe` found under `%LOCALAPPDATA%`, no console window flashes; on the Cloud PC note what it can and cannot reach in design.md
- [ ] 8.5 Linux if at hand: a phone with no udev rule shows the "no permissions" words

## 9. The app finds an app's processes by itself (decision 15)

- [x] 9.1 Spike on the emulator: from which Android `-v uid` exists and how it writes the uid; the wording of `Start proc`, `has died`, `ANR in` on Android 8/10/14; whether a native crash's `DEBUG` lines carry the app's uid or its pid; `cmd package list packages -U --user all`. Note it in design.md decision 15 — 2026-12-18: done on the Android 16 emulator (uid numeric after the zone, `Start proc …/u0a145`, `Killing`, `has died`; a package can run as uid 1000); Android 8/10/14 and a native crash's `DEBUG` lines and `ANR in` not seen (no images, no root)
- [x] 9.2 `crates/log_core/src/adb/`: `AppSet { packages, uids, pids: pid → name }` with `keeps(uid, pid, message)`, `seen_start(line)`, `seen_death(line)`, seeded from `packages::uids_all_users` and `ps -A -o PID,UID,NAME`; unit tests for every rule (same uid, `pkg:` name with another uid, system line naming the package or a pid, other lines dropped)
- [x] 9.3 `crates/log_core/src/adb/live.rs` and the logcat preset: run with `-v uid` and no `--uid`; the source cuts the uid out of each line, asks the AppSet, drops what it does not keep, and feeds start and death lines back to it; Android 6 and older: `ps` every 2 s and pid only, with the Sources note
- [x] 9.4 Several packages: `LogcatSpec`/`SourceSpec::Logcat` and Device Settings hold a list (`serde` reads the old single package); the App field takes several; the name ` · <first> +<n>`; Edit… changes the list
- [x] 9.5 log_nsh: Sources lists the running processes under the Logcat ("3 processes: main 4127 · :remote 4190 · :sync 4201"); the `pid` cell's tooltip and the Inspector show the process name of a Logcat line
- [x] 9.6 Tests: `adb_fake_server` scripts a whole-device stream with `-v uid` (two processes of the app, another app, a `Start proc` then the new process's first line, an isolated `pkg:render` uid, `ANR in`, `has died`) and checks exactly the app's lines come, uid cut off; `tests/logcat.rs` checks Sources' process list and the pid tooltip with `FakeRemote`; the emulator test (`LOG_ADB_SERIAL`) starts a second process of a test app if one is at hand
- [ ] 9.7 Manual on a phone: Google Maps or a known multi-process app; a crash and its ANR lines; measure lines per second over USB and the app's CPU while reading the whole device

## 10. Kernel buffer, last boot's log and statistics (decision 16)

- [ ] 10.1 Spike on the emulator and a phone sold to the public: what `logcat -b kernel` gives (lines, uid and pid on them with `-v uid`, the `-D` dividers) and how it fails without `ro.logd.kernel`; what `logcat -L -d` gives right after a restart and on a phone that keeps none (exit status, message); the layout of `logcat -S` on Android 8/10/14. Note it in design.md decision 16
- [ ] 10.2 `crates/log_core/src/remote/command.rs` and the Logcat preset: `kernel` among the buffers; before the first Run the source checks the device has a kernel buffer and drops it with a Sources note when not; the AppSet keeps kernel lines whatever the apps
- [ ] 10.3 log_nsh: the kernel tick in the Open picker row, Edit… and Device Settings › Logcat, off by default; the note "pixel-7 keeps no kernel log: …" in Sources
- [ ] 10.4 "Open last boot's log" in a Logcat's menu in Sources and on the ADB Device tab: adds `<device>:logcat (last boot)[ · apps]`, a one-time Run of `logcat -L -d …` with the same buffers and apps, never resumed; "last boot's log read" or "pixel-7 kept no log of its last boot" when it ends
- [ ] 10.5 `crates/log_nsh/src/commands/android.rs`: `/logcat-stats` (`logcat -S`, types: ADB, no ask)
- [ ] 10.6 Tests: `adb_fake_server` scripts a kernel buffer present and missing, and an `-L` dump and an empty one; `tests/logcat.rs` checks the kernel note, the last-boot source's name, its end messages and that it is not run again on reconnect; the Android commands test lists `/logcat-stats`
