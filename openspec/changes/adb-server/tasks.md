## 1. Spike

- [ ] 1.1 Against a local sshd (`scripts/` sshd used by the remote tests) and an emulator: open `direct-tcpip` channels to `127.0.0.1:5037` on one session; run `host:version`, `host:track-devices-l` (held 10 minutes), a Logcat and a `sync:` pull at the same time; count channels and note whether OpenSSH's `MaxSessions` limits them; measure Logcat lines per second against the local server. Write it in design.md under "Spike results"
- [ ] 1.2 Over SSH exec on macOS, Linux and (if at hand) OpenSSH for Windows: find `adb` per design decision 4, run `version` and `start-server`; note what works on Windows
- [ ] 1.3 `host:server-status`: from which platform-tools version, the bytes it returns (protobuf or text) for `mdns_enabled`, `mdns_backend`, `log_absolute_path`; `host:mdns:check` on an older server; save recordings under `crates/log_core/src/adb/testdata/`

## 2. log_core

- [ ] 2.1 `adb/mod.rs`: `AdbServer` opens its connections through a `Dial` (TCP to an address, or a channel given by the caller); the port order of design decision 6; tests with the fake server through both
- [ ] 2.2 `remote/`: open a `direct-tcpip` channel on an existing session; error for a refused forward with the server's words; test against the local sshd (env-gated)
- [ ] 2.3 `adb/status.rs`: server status from `host:server-status`, else `host:mdns:check`; fake-server tests from 1.3
- [ ] 2.4 `adb/program.rs`: `kill-server` and `start-server` with `-P` and an optional `ADB_TRACE=all`, only through a function called on the user's press; unit test that nothing else calls it

## 3. log_nsh: the Device's adb server

- [ ] 3.1 `device/mod.rs`, `store.rs`: `adb_server` (Local, Ssh { device }, Address { host, port }), missing reads as Local; delete refused and rename followed as for Jump Servers; tests
- [ ] 3.2 `device/adb.rs`: one server client per server in use; through an SSH Device: connect it first, dial over its session, start adb there (design decision 4), pair there; steps worded as in the spec
- [ ] 3.3 Losing the SSH Device: ADB Devices through it turn to "Connection lost · <ssh> is not reachable", come back after it reconnects; `FakeRemote` test
- [ ] 3.4 `devices/settings.rs`: the adb server part under Name; list title naming the server; the fix per server; Pair greyed at an address; the unencrypted note; "Restart adb server on <ssh>…"
- [ ] 3.5 Address line and status bar: "… on lab-box"; Devices dock row
- [ ] 3.6 `live/picker.rs`: a part "Android devices on <server>" per other server that answers, only while its SSH Device is connected; Follow logcat saves a new Device through the same server; tests

## 4. Settings › Live & remote › ADB

- [ ] 4.1 `prefs.rs`: adb server port; greyed when an environment variable decides
- [ ] 4.2 `settings.rs`: the status line; Restart adb server… and Restart with verbose log… with their question; Open adb log
- [ ] 4.3 Tests in `tests/devices_adb.rs` and the Settings tests: port shown and used, status words, Cancel runs nothing

## 5. Docs and manual checks

- [ ] 5.1 Revise `docs/adr/0033-…` (Restart by the user; servers through SSH or at an address); `CONTEXT.md` **Device**, **Connect**
- [ ] 5.2 Manual: the Cloud PC, a phone plugged into a Mac reached over SSH; follow its Logcat, pull a file, install an APK, unplug and plug back, sleep the Mac
- [ ] 5.3 Manual: Restart adb server next to a running Android Studio; Restart with verbose log, Open adb log
