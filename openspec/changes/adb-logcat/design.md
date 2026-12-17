## Context

This change is the first half of what `adb-device` described (split on 2026-12-17; the second half is `adb-files`). Decisions 1 to 8 and 13 come from `adb-device`, revised where later decisions changed the ground; 9 to 12 are new, from walking through how a user reads Logcat.

What is there today:

- `device::Kind` has `Ssh`, `Adb`, `Serial`, `Telnet`, `Browser`. Device Settings saves, for ADB, `adb_serial`, `host` and `port` (5555 by default). `Device::address()`, `short()` and `copy_address()` already write an ADB Device as "USB · R58N123ABC" or "192.168.1.20:5555".
- `Kind::built()` (`device/mod.rs`) is true only for SSH: Add Device greys ADB "not built yet", `devices.add` refuses it (ticket 04).
- Everything that goes over the network is behind `device::Remote` (`device/remote.rs`); `device::remote()` gives `SshRemote` or, in tests, `FakeRemote`.
- `RemoteCommandSource` (log_core) reads a command's output over an SSH exec channel with Runs, Generations, Restart, Restart on exit, Pause held at the source, Resume By Time for a preset and `supervise` for reconnecting. It takes a `RemoteHub` and a `ServerStore`: it only knows SSH.
- The built-in Log Format "logcat" (`formats.rs`) reads `%{TIMESTAMP} %{INT:pid} %{INT:tid} %{LEVEL} %{DATA:module}: %{GREEDY:message}`; Auto-detect knows the threadtime form without a year (placeholder year 1972).
- A Live Log Space may follow several Devices on one timeline, each with a manual Clock Offset (ADR-0031). The app never sets an offset by itself.
- Serial, Telnet and Browser Device tabs show one "what to read" panel with Follow (`device-connection`, "Chọn thứ để đọc ở Device không có Device Files"). The this-computer change adds "Follow a browser…" to the Open picker: one step that reuses or makes a Device and follows.
- Terminal Commands carry the Connection Types they run on (`types = ["adb"]`); a Command Set can be limited to some Devices.

Constraints: cells show only text of the stored line (ADR-0007); the app never adds words to a command the user typed (L28) and never escalates (L9); macOS and a Windows 11 Cloud PC; tests do not need a phone.

## Goals / Non-Goals

**Goals:**
- From a phone plugged in to its Logcat in a Live Log Space in one step, on macOS, Windows and Linux, over USB, Wi-Fi and with emulators, next to Android Studio without disturbing it.
- Every state adb reports said in plain words with what to do.
- Unplugging, Wi-Fi loss and adb server restarts need nothing from the user and lose no line the device still holds.
- Logcat lines fill TIMESTAMP (with a real year), LEVEL, MODULE (the tag), pid and tid.
- The Terminal and Terminal Commands work on ADB Devices, with a ready Command Set for the usual Android actions.
- Testable with `FakeRemote` (UI) and a fake adb server (protocol).

**Non-Goals:**
- Device Files, Transfers, APK install, Device Shell (`adb-files`).
- A process name or package column: logcat writes only the ids (ADR-0007). The process name is shown in the `pid` cell's tooltip, the Inspector and Sources instead (decision 15).
- Shipping an `adb` program: a fixed version fights Android Studio's server (decision 3).
- An adb server on another machine through an SSH Device (`adb-over-ssh`, later; decision 1 leaves the place for it).
- Vendor-specific advice (Xiaomi, Huawei, Oppo): collected during the spike, written as words for the error that shows it, mostly in `adb-files` (install).
- A full Logcat on Android older than 7 (decision 7).
- Crash events, screenshots, screen recording, `logcat -L`, dropbox, collapsing repeated lines, alerts: tickets for later.

## Decisions

### 1. Talk to the local adb server; run the `adb` program only to start it and to pair

As `adb-device` decision 1, unchanged in substance. The app speaks the protocol the `adb` program speaks to the server (AOSP `packages/modules/adb`: `SERVICES.TXT`, `protocol.txt`): a 4-hex-digit length and a service name, `OKAY` or `FAIL` and a message. Services used here: `host:version`, `host:devices-l`, `host:track-devices-l`, `host:connect:`, `host:transport:<serial>` then `shell,v2,raw:<cmd>`, `shell:`/`exec:` (older devices), `host-serial:<serial>:features`.

Shelling out to `adb` for each call was rejected: a polled device list, a process per call and console windows on Windows, and an `adb` of another version kills Android Studio's server. Our own USB stack was rejected: the server already owns the USB devices and the user's keys.

**New:** the server's address is a value handed to the client (`AdbServer { addr }`), read from `ADB_SERVER_SOCKET`, `ANDROID_ADB_SERVER_PORT`, else `127.0.0.1:5037`. Nothing else in the client assumes it is local, so `adb-over-ssh` can later hand it the local end of an SSH tunnel to another machine's server.

The `adb_client` crate speaks the same protocol; the spike tries it (task 1.3) and it is used if it covers shell v2, `track-devices-l` and pairing without a USB stack. Otherwise the client is ours on tokio's `TcpStream`.

### 2. Finding the `adb` program

As `adb-device` decision 2: the ADB program setting; `$ANDROID_HOME/platform-tools`, `$ANDROID_SDK_ROOT/platform-tools`; the SDK's usual folder per OS; `/opt/homebrew/bin`, `/usr/local/bin` on macOS; then `PATH`. The first that answers `adb version` wins. `CREATE_NO_WINDOW` on Windows. If no server runs and no program is found: "adb was not found. Install Android SDK Platform-Tools, or set Settings › Live & remote › ADB program." If a server runs, no program is needed.

No `adb` is shipped with the app.

### 3. Never disturb another tool's server

As `adb-device` decision 3: use whatever server answers `host:version`, whatever its version; `adb start-server` only when nothing answers; never `adb kill-server`. Before `adb pair`, if the program's version differs from the server's, ask: "Your adb (41) is not the running adb server (40): pairing restarts the server and drops Android Studio's devices. Pair anyway?". Pairing needs platform-tools 30 or newer; an older program is refused there with that reason. No version warning anywhere else.

### 4. Which device is the Device

As `adb-device` decision 4: by `adb_serial`; else the mDNS transport adb found for that serial (Wireless debugging); else `host:port`, after `host:connect` when needed. Reached by address with a serial saved, the app reads `getprop ro.serialno` and refuses another device, naming both. A Device with neither connects only when adb sees exactly one device and says which.

### 5. Connecting and the states adb reports

As `adb-device` decision 5, with one change: **`offline` waits** instead of failing after 30 s. While the Device is in use (its tab open or a source following it) the app waits for the transport to become `device`, saying "The device is offline: unplug it and plug it back, or restart Wireless debugging", as it waits for `unauthorized`. `authorizing` and `connecting` still fail after 30 s: they mean the handshake is stuck. Cancel stops the wait.

| adb state | What the step says | What happens |
|---|---|---|
| `device` | — | `Ready` with the round trip of `shell,v2,raw:true` |
| `unauthorized` | "Allow USB debugging on the device: unlock it and tap Allow" | waits for `device` |
| `offline` | "The device is offline: unplug it and plug it back, or restart Wireless debugging" | waits for `device` |
| `authorizing`, `connecting` | "Waiting for the device to answer" | waits 30 s, then Failed |
| `no permissions` (Linux) | "This computer may not open the device: add a udev rule for it, or add yourself to the plugdev group" | Failed |
| `recovery`, `sideload`, `bootloader`, `rescue` | "The device is in recovery mode" (etc.) | Failed |
| not seen | USB: "Not plugged in, or USB debugging is off (Settings › Developer options)", on Windows adding "Windows may need the phone maker's USB driver". Wi-Fi: adb's words, and "Pair it first: Settings › Pair with code…" when it failed to authenticate | Failed |

Steps are shown where the Device is being connected: in the Device tab's panel (decision 11), or on the picker row (decision 9). The status bar reads "Connected · USB · 4 ms" (Wi-Fi, Emulator).

### 6. Losing and finding the device again

As `adb-device` decision 6: one `host:track-devices-l` stream while any ADB Device is in use; a transport that leaves or stops being `device` turns the Device Lost and its sources draw a `Disconnected` Break; when adb shows it as `device` again everything carries on, nothing polled. USB waits as long as the Device is in use; Wi-Fi also sends `host:connect` with the SSH backoff and stops after 5 minutes. The adb server going away turns every ADB Device Lost; after 1 s the app connects again, starting a server only if none came back.

### 7. Logcat: what is run, and how its lines become columns

```
logcat -v threadtime -v year -v zone -v uid -b <buffers> -T <count or time>
```

As `adb-device` decision 7 (year and zone; the built-in "logcat" format with `pid`, `tid`, MODULE; `--------- beginning of …` kept as written; Auto-detect learns the year form; buffers main, system, crash by default, events and radio offered; `--uid` with a `--pid` fallback re-run on each new process; Android 6 and older: no year, no app, no Resume By Time), with the clock paragraph revised for ADR-0031:

- **Device's clock.** Times are as the device wrote them. A Live Log Space may hold a Logcat next to a server's log or another phone's Logcat, so the Logcat's Device has a Clock Offset like any Device, 0 by default, set only by the user. On connect the app compares the device's clock with this computer's (`date +%s.%N` against the round trip); when they differ by more than 1 s, Sources shows it next to that Device's offset ("pixel-7's clock is 3 min 12 s behind this computer"), as information. The app never sets the offset from it.

**`-v uid` is used, and taken off before a line is kept** (revised 2026-12-17, decision 15): the uid logcat writes before the pid is read by the source to sort lines, then cut out, so the stored line and the built-in format are those of `-v threadtime`. `--uid` is no longer passed.

### 8. Logcat is a Remote Command written by a preset; one source for SSH and ADB

As `adb-device` decision 8: `supervise` and `RemoteCommandSource` take a small transport trait (connect or wait, `exec_stream`, `is_closed`, end a run); `SshTransport` wraps what is there unchanged; `AdbTransport` runs over the adb server. `PresetFields::Logcat { buffers, package, lines }` renders the command; first Run `-T <Live Window>`; Resume By Time `-T <seconds>.<nanos>` with the boundary lines dropped; Restart on exit always on. Named `pixel-7:logcat` (`pixel-7:logcat · com.example.shop`), the command in its tooltip. `Follow::Logcat(LogcatSpec { buffers, package })`, saved as `SourceSpec::Logcat { device, buffers, package }`. Edit… changes buffers and app in place with a Break and a new Generation.

### 9. Android devices in the Open picker: one step from plug-in to Logcat

The Open picker gets a part "Android devices", after This computer, shown when the adb server answers or an ADB Device is saved. It lists, live from `host:track-devices-l`, one row per device adb sees: model, how it is reached (USB, Wi-Fi, Emulator), its state in words, the App field (decision 10) and "Follow logcat". A saved ADB Device that adb does not see now is listed greyed, "not plugged in".

"Follow logcat" does, in order:
1. Use the saved ADB Device whose serial is the device's (by mDNS name too). If none, save one: name from the model in kebab case ("pixel-7"; "pixel-7 2" when taken), serial, no address, Logcat defaults. It is an ordinary ADB Device afterwards.
2. Connect it, showing the steps under the row. `unauthorized` shows "Allow USB debugging on the phone: unlock it and tap Allow" on the row and continues by itself once allowed.
3. Follow its Logcat with the buffers of the Device and the app of the row, into the Live Log Space chosen in the picker's target (by default a new one named after the Device; an open Live Log Space may be picked, per ADR-0031).

When adb is not running and no program is found, the part shows one line with the "adb was not found…" sentence and a link to the setting. When adb sees nothing: "adb sees no device. Plug one in with USB debugging on, or pair one over Wi-Fi." The same rows are reachable from the Command Palette ("Follow Android logcat…").

*Why the picker and not only the Devices dock:* the dock lists saved Devices; a phone plugged in for the first time is not one yet. Add Device › Connect with ADB › pick › double click › tick › Follow is six steps; this is one, as Quick Connect and "Follow a browser…" do for their kinds.

### 10. The app is chosen on the Logcat

The App field appears wherever a Logcat is about to be followed or edited: the picker row, the ADB Device tab's Logcat (decision 11), and Edit… of a Logcat in Sources. It is a text field with suggestions: the packages installed on the device (`cmd package list packages -3`, third-party only, then all when typed text matches none), fetched once per connect and on focus after an install. Empty means every app.

Device Settings › Logcat keeps the **default app** and default buffers: what a new Logcat of that Device starts with. Changing the default does not touch Logcats already followed. The default app is also the Device Variable `package`, so the Android Command Set (decision 12) and the user's own commands use the same value; editing either edits both.

### 11. The ADB Device tab before Device Files

Until `adb-files`, a connected ADB Device's tab shows the "what to read" panel that Serial, Telnet and Browser have:
- **Logcat**: buffers (ticks), App (decision 10), the last few lines it would read, and Follow.
- **Command**: a command box with recent commands, the last few lines of the chosen one, and Follow, read as a Remote Command (`pixel-7$ dumpsys battery`).
- The bottom bar: target Log Space and Follow; the connect steps above the panel while connecting; no Open a copy.

`adb-files` replaces this panel with Device Files (with Logcat as its first row) beside a Device Shell.

### 12. Terminal, Terminal Commands and the Android Command Set

- **`!` and Terminal Commands:** `Remote::exec` through `shell,v2,raw:<command>`: stdout and stderr apart, and the exit status. Without shell v2: `shell:`, both mixed, no exit status, and the Terminal says once "pixel-7 (Android 6) gives no exit status". The device's shell is Android's `sh` (mksh, toybox).
- **Remote Commands over ADB** run through the same source as a Logcat (decision 8), exactly as typed. The SSH check against raising privileges applies, with `su` counted like `sudo`.
- **Android Command Set.** When the first ADB Device is saved (by Add Device or by decision 9) and no Command Set named "Android" exists, the app writes one into the user's own commands, limited to Connection Type ADB:
  - `/app-restart`: `am force-stop {package} && monkey -p {package} -c android.intent.category.LAUNCHER 1`
  - `/app-stop`: `am force-stop {package}`
  - `/logcat-clear`: `logcat -c` with `ask` (it empties the device's buffers for every reader)

  They are ordinary user commands: editable, deletable, renamable; once deleted the Set is not made again. Not built-in commands, because built-in names cannot be hidden or taken by the user. A command that needs `{package}` on a Device without it says "pixel-7 has no package: set the app in its Logcat settings".

*Why a Command Set and not buttons:* the OpenLog description asked for buttons (clear logcat, restart app); Terminal Commands already are named actions with Shortcuts, chips, MCP and "Run on", so a button would be a second way to do the same.

### 13. One `Remote`, routed by Connection Type

`device::remote()` routes SSH to `SshRemote`, ADB to `AdbRemote`, Serial and Telnet to "not built yet". `Kind::built()` and `Device::supported()` become true for ADB: Add Device no longer greys it. `Remote` gains `discover(kind)` (the devices adb sees, as a stream) and `packages(d)` with defaults. `AdbRemote::list`, `upload`, `read_file`, `shell` answer "comes with Device Files" until `adb-files`.

### 14. Saved data

- `device::Extra` gets `logcat_buffers: Vec<String>` (empty: main, system, crash), `serde(default)`. The default app is the Device Variable `package`.
- `saved.rs` `SourceSpec::Logcat { device, buffers, package }`.
- `prefs.rs` `Kind::Path` for ADB program.

## Spike results

Run 2026-12-17 against `adb` 1.0.41 (platform-tools 37.0.0) and an Android 16 (API 36) arm64 emulator, through a Python script speaking the protocol (no cargo build). Recordings: `crates/log_core/src/adb/testdata/` (`index.txt` names each service); sample lines: `crates/log_core/src/parser/testdata/logcat_year_zone.txt`.

- **Replies.** A host service answers `OKAY` + 4-hex length + payload (`host:version` → `0029` = 41), or `FAIL` + 4-hex length + message (`device 'NOPE123' not found`, `unknown host service 'no-such-service'`). `host:transport:<serial>` answers a bare `OKAY`, then the next service is sent on the same socket and answers its own `OKAY`.
- **`host:devices-l` / `track-devices-l`.** One line per device: serial, padding, state, then `product:` `model:` `device:` `transport_id:`. While a device is `offline` or `authorizing` the line may carry only `transport_id:` (no model). `track-devices-l` sends the whole list on every change, length-prefixed, an empty list as `0000`. An emulator reboot gave: device → offline → (empty) → offline → authorizing → offline → device, with a new `transport_id`. So a device is known by its serial, never by its transport id, and its model is kept from the last line that had it.
- **features** (Android 16): `shell_v2,cmd,stat_v2,ls_v2,fixed_push_mkdir,apex,abb,fixed_push_symlink_timestamp,abb_exec,remount_shell,track_app,sendrecv_v2,…`.
- **Shell v2 packets:** `[id u8][len u32 LE][data]`; ids 0 stdin, 1 stdout, 2 stderr, 3 exit (one byte), 4 close stdin, 5 window size. `exit 3` → `03 01000000 03`. Closing stdin is id **4** (sending id 3 is ignored: `cat` never ends). A PTY shell (`shell,v2,pty,…`) starts at size `0 0` until a window size packet. `shell:` (v1) mixes stdout and stderr with no exit status.
- **Logcat layout** with `-v threadtime -v year -v zone`: `2026-12-17 08:36:07.701 +0700  1251  1918 I TrustedTime: …`. The tag is padded with spaces before ` :` when short (`W HWUI    : Image decoding…`): MODULE must be trimmed. `--------- beginning of main` lines come first. An unknown buffer fails on stderr with exit status 1 (`logcat: Unknown -b buffer 'nope'.`).
- **`-T <seconds>.<nanos>`** is accepted and returns the lines since that instant (`logcat --help`: `'MM-DD hh:mm:ss.mmm…'`, `'YYYY-MM-DD hh:mm:ss.mmm…'` or `'sssss.mmm…'`). **`--uid=1000`** is accepted. **`date +%s.%N`** gives nanoseconds. `cmd package list packages -U <pkg>` answers `package:<name> uid:<uid>` and also matches longer names starting with it (`com.android.settings.auto_generated_rro_product__`): the exact name must be picked from the answer.
- **Not checked yet:** Android 7, 10 and 14 (no system images on this machine; they need a download), a USB phone (unauthorized, unplug), `no permissions` on Linux. The client is written to the protocol above and the old-version fallbacks of decision 7 stay as designed until checked.
- **`adb_client` crate (4.0.1):** synchronous (`std::net::TcpStream`), tracks with `host:track-devices` (not `-l`), shell v2 without window size, and brings its own RSA/bigint stack even without `usb`. Not used: the client is ours on tokio (decision 1).
- **Vendor ROMs:** none met (emulator only).

## Risks / Trade-offs

- **[Protocol is not a public API]** → stable for a decade; fake-server tests pin it; env-gated tests catch a change.
- **[`--uid`, `-T <epoch>` not on every Android]** → the spike notes from which version; older ones fall back and say so.
- **[Wireless debugging changes its port]** → a Device saved by serial is found by mDNS without the port.
- **[logd drops lines while the device is away]** → the Break says from when it resumed; lines the device no longer holds are gone.
- **[Device clock jumps back]** → `resume.rs` stops dropping after 1,000 older lines and draws "device clock went back, lines may be repeated".
- **[Vendor ROMs]** some (Huawei, Honor) log little below a level unless a hidden setting is on; the spike records what can be detected, and the Logcat says it reads few lines rather than guessing why.
- **[The picker creates Devices]** a user who follows many phones gets many saved Devices → they are named after the model and listed in the dock like any; Delete works.
- **[Android Command Set appears unasked]** → only once, only when an ADB Device is first saved, and it is the user's to edit or delete.
- **[Windows Cloud PC]** has no USB phone and often cannot reach a phone's Wi-Fi → until `adb-over-ssh`, ADB there works for devices on its network or with `ADB_SERVER_SOCKET` set by hand.

## Migration Plan

- `devices.json`: new fields default to empty; an ADB Device saved before connects with what it has.
- `RemoteCommandSource` and `supervise` change their inputs, not their behaviour: the SSH tests pass unchanged before ADB uses them (task 3.1).
- Rollback: remove the change; ADB greys again; a Log Space with a Logcat opens without it.
- Archive before `adb-files`: both add requirements to `adb-device` and modify `device-connection`'s "Device ADB".

### 15. The app finds an app's processes by itself (2026-12-17)

The user names the app; the app works out which processes are its, so a multi-process app, a process that starts later, an isolated service and the system's lines about the app (start, death, ANR) all come with no choice made. Reading by `--uid` alone missed the last three: an isolated process has its own uid, and the system logs under uid 1000.

```
logcat (whole device, -v uid) ──▶ AppSet filter in the source ──▶ kept lines (uid cut off)
                                      ▲
   at start: package uids (`cmd package list packages -U --user all`)
             + `ps -A -o PID,UID,NAME`: name == pkg or starts with `pkg:`
   while reading: system_server "Start proc <pid>:<name>/<uid>"  → add
                  "Process <name> (pid N) has died"              → remove
```

- **The filter lives in the source** (`log_core::adb::live`), not in the view: a line not kept is dropped before it is stored, so the Live Window holds only the app's lines, as with `--uid` before.
- **Kept**: uid in the AppSet's uids; or pid in the AppSet's pids; or uid 1000 and the message names a package of the AppSet or one of its pids.
- **No line of a new process is lost**: logd orders lines, and system_server logs `Start proc` before the new process can log, so the AppSet has the uid before the first line of that process is filtered. The `Start proc` line itself is kept (uid 1000, names the package).
- **Rejected: `--uid=<list>` and a Replace whenever a new uid shows up.** A restart per new process, and still no system lines, and the isolated uid is known only after that process ran.
- **Rejected: polling `ps` on Android 7+.** A process that logs and dies between two polls would be lost; the stream already says when processes start.
- **Cost**: the whole device's logcat crosses the cable (500 to 2,000 lines a second on a busy phone) and is parsed only up to the uid and pid before being dropped. To be measured in 1.1.
- **Android 6 and older** have no `-v uid`: the source asks `ps` every 2 s and keeps lines by pid; Sources says the first lines of a new process may be missed.
- **Process names**: the AppSet keeps pid → name; Sources lists the running ones under the Logcat, the `pid` cell's tooltip and the Inspector read it (ADR-0007: never in a cell).
- **Not the app's**: processes of other packages it uses (WebView renderer, Play services); nothing ties them to the app reliably.
- **Spike results (2026-12-18, Android 16 / API 36 emulator, no root; samples in `crates/log_core/src/adb/testdata/logcat_uid_app_lines.txt`):**
  - `-v uid` writes the uid **as a number**, a column before pid and tid, after the zone: `2026-12-18 00:01:06.205 +0700 10145  5019  5019 I .apps.messaging: …` (`1000   629   658` for the system). The name form (`u0_a145`) is "if permitted" per `logcat --help`; the shell user got numbers. The parser takes both.
  - `Start proc <pid>:<name>/u0a145 for service {…}` (uid as `u0a145`, not a number), logged by `ActivityManager` under uid 1000, before the process's first line. `Killing <pid>:<name>/u0a145 (adj 700): stop <pkg> due to …` on a force-stop; `Process <name> (pid N) has died: prcp BFGS` when a process dies. Both remove a pid.
  - `ps -A -o PID,UID,NAME` gives the uid as a number and the process name (`1073  1000 com.android.settings`). Kernel threads are named `[kworker/…]`.
  - `cmd package list packages -U --user all <pkg>` is accepted (`package:com.google.android.apps.messaging uid:10145`).
  - **A package can run as the system uid.** `com.android.settings` has uid 1000: the uid rule would then keep everything the system logs. A package uid below 10000 (shared system uids) is therefore not added to the AppSet's uids; such an app is found by its pids only.
  - A crash (`am crash`) writes `FATAL EXCEPTION` / `Process: <name>, PID: N` under the app's uid in the crash buffer; the app's other processes keep logging. A native crash's `DEBUG` lines and `ANR in` could not be provoked (no root, no debuggable app): still to see on a phone (9.7).
  - Android 8, 10 and 14 not checked (no images here); `-v uid` on older versions is taken from the AOSP source (added in Android 7, API 24); the Android 6 path stays as designed.

### 16. Kernel buffer, last boot's log and statistics (2026-12-17)

From the OpenLog description (3.3, 3.5) and the logcat options not used so far.

- **Kernel buffer (`-b kernel`).** A sixth buffer to tick, off by default. logd fills it only when the build lets it (`ro.logd.kernel`, on by default for eng and userdebug builds and emulators, mostly off on phones sold to the public); otherwise logcat fails on that buffer or gives nothing. Before the first Run the source checks whether the device has the buffer (perhaps `logcat -g -b kernel`; spike 10.1 says how a missing buffer shows), drops `kernel` when it has none and says so in Sources.
  - Kernel lines belong to no app, so the AppSet (decision 15) keeps them whatever apps are set: the user ticked the buffer to see them. How the source tells a kernel line from others is fixed by spike 10.1: logcat's `--------- switch to kernel` dividers (`-D`), or the uid and pid logd writes on them (0 or the reading thread).
- **Last boot's log (`-L`).** A second source beside the followed Logcat, made by "Open last boot's log": `logcat -L -d -v threadtime -v year -v zone [-v uid] -b <buffers>`, read once and ended, never resumed. It is a Run like any other, so its lines go to the Remote Cache and join the timeline; its times are before every line of the followed Logcat.
  - The AppSet starts from the package uids only (they hold across a restart; the pids do not) and learns pids from the `Start proc` lines in that log.
  - The log comes from pstore (pmsg ramoops). Many phones keep none, and those that do keep a few hundred KB at most: "kept no log" is a normal answer, not an error.
- **Statistics (`-S`).** `/logcat-stats` (`logcat -S`) joins `/app-restart`, `/app-stop` and `/logcat-clear` in the Android commands, its output in the Device's Terminal. It answers "who fills the buffers" for the whole device, including apps the Logcat does not read; Distinct Count already answers it for the lines read.
  - The Android commands are written once (the mark file of the notes below): a user who already has them does not get `/logcat-stats`. None is released yet, so this is accepted.
  - *Not done:* a Statistics panel that parses `-S` into a table with Hide buttons. The output's layout changes between Android versions; a table can come after quick-hide-and-saved-filters, as its own change.

## Open Questions

- Should "Android devices" also list devices adb sees in the Devices dock itself (unsaved, greyed), or is the picker enough?
- ~~Is a Logcat of several apps worth it?~~ Yes: the App field takes several packages (decision 15).


## Notes from implementation (2026-12-17)

- **The Android commands live in "My commands", made once.** Instead of a named Command Set, `/app-restart`, `/app-stop` and `/logcat-clear` (types: ADB) are written into the user's own commands when the first ADB Device is saved; a mark file (`android-commands-made` in the config folder) keeps them from coming back after they are edited, renamed or deleted. A step that still holds `{package}` on a Device with no app says so instead of running.
- **The app's uid is looked up by the source, on the device.** A Logcat of one app starts its source at once; before its first Run the source reaches the device and reads the uid (`cmd package list packages -U`), trying again for up to 5 minutes while the device cannot be reached, so a Logcat reopened before its phone is plugged in waits instead of failing. Edit… of a Logcat looks the uid up first (off the UI thread), then sends the running source a Replace: the lines read stay, a Break before the new ones.
- **A shell without protocol v2 gives no exit status.** On such a device a Terminal Command step that ends with no status is taken as done, and the Terminal says once per Device that it gives no exit status.
- **Android 6 and older (no `-v year`):** Sources says "Logcat times have no year on this device" from the Android version read at connect; not checked on such a device yet (1.2).
