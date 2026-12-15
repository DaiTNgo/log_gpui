## Context

What is there today:

- `device::Kind` has `Ssh`, `Adb`, `Serial`, `Telnet`. Device Settings saves, for ADB, `adb_serial`, `host` and `port` (5555 by default) in `devices.json` (`device::Extra`). `Device::address()`, `short()` and `copy_address()` already write an ADB Device as "USB · R58N123ABC" or "192.168.1.20:5555".
- `Device::supported()` is true only for SSH. Everywhere it is false the app shows `devices/tab.rs` `unsupported`, hides the dock, offers no Connect, and `commands/run.rs` offers no Terminal Command.
- Everything that goes over the network is behind `device::Remote` (`device/remote.rs`): `connect` (with `ConnEvent` steps, questions and `Ready`/`Failed`), `disconnect`, `list`, `mkdir`, `delete`, `upload`, `read_file`/`download`, `shell` (+ `ShellIn::Resize`), `shell_cwd`, `exec` (the Terminal's `!`), `follow`/`follow_from` (a `Follow::File` or `Follow::Command` as a `log_core::live::SourceHandle`). `device::remote()` gives one `Remote` for the whole app: `SshRemote` (log_core's `RemoteHub`), or `FakeRemote` in tests.
- Live sources are log_core's: `RemoteFileSource` (SFTP by byte offset, Rotated Files, Starting Time) and `RemoteCommandSource` (a command over an SSH exec channel: Runs, Generations, Restart, Restart on exit, Pause held at the source, Resume By Time for a preset, `supervise` for reconnecting). Both take a `RemoteHub` and a `ServerStore`: they only know SSH.
- Live Globs are made in log_nsh by listing the folder now and then (`live/picker.rs`) and following each file: they work over any `Remote` that lists and follows files.
- The built-in Log Format "logcat" (`formats.rs`) is `%{TIMESTAMP:timestamp} %{INT:pid} %{INT:tid} %{LEVEL:level} %{DATA:module}: %{GREEDY:message}` for files named `logcat*`. Auto-detect knows `09-05 12:34:56.789  1234  5678 E Tag: message` (`parser/text.rs` `RE_LOGCAT`) and reads its time in the placeholder year 1972 (`parser/time.rs`).
- Times are read on the file's own clock: a zone is dropped, never converted (`read_timestamp`).

Constraints that matter here: one Live Log Space follows one place (one Device, or this computer); cells show only text of the stored line (ADR-0007); the app never adds words to a command the user typed (L28) and never escalates (L9); the user runs on macOS and on a Windows 11 Cloud PC; tests do not need a phone.

## Goals / Non-Goals

**Goals:**
- An ADB Device does what CONTEXT.md says an ADB Device does: Connect, Logcat, Device Files (with Logcat first), Transfers with `adb push`/`pull`, APK install, folders and delete, Device Shell, the Terminal's `!` and Terminal Commands.
- Works the same on macOS, Windows and Linux, over USB, Wi-Fi and with emulators, and next to Android Studio without disturbing it.
- Every state adb can report is said in plain words with what to do.
- Unplugging and plugging back, or losing Wi-Fi, needs nothing from the user and loses no Logcat line the device still holds.
- Logcat lines fill TIMESTAMP, LEVEL, MODULE (the tag), pid and tid, with a real year.
- All of it testable with `FakeRemote` (the UI) and a fake adb server (the protocol), with a manual check on a real device.

**Non-Goals:**
- Serial and Telnet Devices.
- Rotated Files, Starting Time, Load more and Open in full for a file followed over ADB. (A Remote Copy and Download read it whole.)
- Device Files following the Device Shell's folder over ADB (CONTEXT.md keeps that to SSH).
- A process name or package column: logcat writes only the pid and tid, and a name looked up elsewhere would be text that is not in the line (ADR-0007).
- Rename in Device Files: no `Remote` has it yet (SSH neither); it comes with its own change for both.
- Split APKs, `.aab`, `adb tcpip`, `adb reverse`/`forward`, screen capture, `bugreport`, root (`adb root`), sideload, bootloader states beyond naming them.
- Talking to a device without the adb server (our own USB stack and RSA keys).
- A full Logcat on Android older than 7: there it is read without a year and without the one-app choice (decision 7).

## Decisions

### 1. Talk to the local adb server; run the `adb` program only to start it and to pair

Three ways were weighed:

| | Shell out to `adb` for everything | Speak the adb server's local protocol | Speak to the device ourselves (USB, RSA keys) |
|---|---|---|---|
| Device list and its changes | parse `adb devices -l`, poll | `host:track-devices-l`: a push on every change | own USB enumeration, drivers |
| File list | parse `ls -l` of toybox (differs by version and locale) | `sync:` LIST/LIS2: name, mode, size, time as numbers | same as server, but ours |
| Transfer progress | only printed to a terminal | bytes counted as sent | yes |
| stdout/stderr apart, exit status | `adb shell` v2 gives them | shell protocol v2 packets | yes |
| Shell window size | only when our side is a terminal (we have no local PTY) | window size packet | yes |
| Next to Android Studio | a different `adb` version kills its server | uses whatever server runs, any version | fights it for the USB device |
| Windows | a process per call, console windows to hide | one TCP socket per call | WinUSB driver per phone |

The app speaks the protocol the `adb` program itself speaks to the server (`SERVICES.TXT`, `SYNC.TXT`, `protocol.txt` in AOSP `packages/modules/adb`): connect to `127.0.0.1:5037` (or `ANDROID_ADB_SERVER_PORT`, or `ADB_SERVER_SOCKET=tcp:host:port`, as the `adb` program honours them), send a 4-hex-digit length and a service name, read `OKAY` or `FAIL` and a message. The services used: `host:version`, `host:devices-l`, `host:track-devices-l`, `host:connect:<host>:<port>`, `host:disconnect:<host>:<port>`, `host:transport:<serial>` then `shell,v2,raw:<cmd>`, `shell,v2,pty,TERM=xterm-256color:`, `shell:`/`exec:` (older devices), `sync:`, `exec:cmd package install -S <size>` (or `abb_exec:` where the device has it), and `host-serial:<serial>:features` to know what the device can do.

The `adb` program is run only to start the server when nothing answers on its port (`adb start-server`) and for `adb pair <host>:<port> <code>`. Both are rare and both are what the program does best.

*Why not shell out:* less code at first, but the list, the progress, the window size and the Android Studio problem each need the protocol in the end; parsing `ls` output of every Android version is a tar pit.
*Why not our own USB stack:* the adb server already owns the USB devices and the user's keys (`~/.android/adbkey`); a second owner would fight it, and Windows would need drivers.
*The `adb_client` crate* speaks the same server protocol. Task 1.3 tries it against an emulator; it is used if it covers shell v2 with window size, `track-devices-l`, `sync` with progress and streamed install without pulling in a USB stack. Otherwise the client is ours (`log_core/src/adb/`, a few hundred lines on tokio's `TcpStream`), which is the plan the tasks are written for.

### 2. Finding the `adb` program

Looked for in this order, the first that runs `adb version` wins:
1. The **ADB program** setting (Settings › Live & remote, group "ADB"; a path; empty by default: "Found by itself").
2. `$ANDROID_HOME/platform-tools`, `$ANDROID_SDK_ROOT/platform-tools`.
3. The SDK's usual folder: `~/Library/Android/sdk/platform-tools` (macOS), `%LOCALAPPDATA%\Android\Sdk\platform-tools` (Windows), `~/Android/Sdk/platform-tools` (Linux).
4. `/opt/homebrew/bin`, `/usr/local/bin` (macOS), then `PATH`.

The macOS places are looked at explicitly because an app opened from Finder does not get the PATH of the user's shell. On Windows the name is `adb.exe` and it is started with `CREATE_NO_WINDOW` so no console flashes.

If no server runs and no program is found, Connect fails with one sentence: "adb was not found. Install Android SDK Platform-Tools, or set Settings › Live & remote › ADB program." If a server runs, no program is needed at all.

Settings shows under the field what was found ("Found /Users/…/platform-tools/adb · 1.0.41 · server 1.0.41 running").

### 3. Never disturb another tool's server

An `adb` program whose version differs from the running server kills that server and starts its own: that is how Android Studio and a terminal fight. So:
- The app asks `host:version` first and uses whatever server answers, whatever its version.
- It runs `adb start-server` only when nothing answers.
- Before `adb pair` it compares the program's version with the server's; if they differ it asks "Your adb (41) is not the running adb server (40): pairing restarts the server and drops Android Studio's devices. Pair anyway?".
- It never runs `adb kill-server`.

If the server goes away while the app uses it (the user ran `adb kill-server`), every ADB Device turns Lost; after 1 s the app connects again, starting a server only if none came back.

### 4. Which device is the Device

A Device keeps `adb_serial` (the device's own serial, as `adb devices -l` shows it over USB) and, for Wi-Fi, `host` and `port`. To reach it the app looks at what adb sees (`host:devices-l`) and takes, in order:
1. the transport whose serial is `adb_serial` (USB; also `emulator-5554`);
2. the transport adb found by mDNS for that serial (`adb-<serial>-<id>._adb-tls-connect._tcp`): Wireless debugging of a paired phone, reached with no address saved;
3. with `host` set: the transport `<host>:<port>`, after `host:connect:<host>:<port>` if adb has none yet.

When a transport is found by address and `adb_serial` is set, the app reads `getprop ro.serialno` and refuses another device: "192.168.1.20:5555 is another device (serial 9A1B…), not pixel-7 (R58N123ABC)". An address handed out again by the router must never read the wrong phone's logs.

A Device with neither serial nor address connects only when adb sees exactly one device, and says so in its steps ("Using the only device adb sees: Pixel 7, R58N123ABC"); with several it fails and lists them.

Discovery: in Device Settings, the ADB section lists what adb sees, live (`host:track-devices-l`), one row each: model, serial, USB/Wi-Fi/emulator and state. A click fills the serial (and the name, while it is still "new-device"). Add Device stays as it is (a new Device opened on its Settings): switching "Connect with" to ADB shows that list at once.

### 5. Connecting, the states adb reports, and Connect's steps

Connect, as `ConnEvent`s in the Device tab's Shell (as SSH prints its steps):
- "Reaching the adb server (127.0.0.1:5037)" → "Started adb 1.0.41 (…/platform-tools/adb)" when it had to.
- "Connecting to 192.168.1.20:5555" for Wi-Fi.
- "Found Pixel 7 (R58N123ABC) over USB".
- Then by state:

| adb state | What the step says | What happens |
|---|---|---|
| `device` | — | `Ready` with the round trip of `shell,v2,raw:true` |
| `unauthorized` | "Allow USB debugging on the device: unlock it and tap Allow" | waits (track-devices) until `device`; Cancel stops |
| `authorizing`, `connecting` | "Waiting for the device to answer" | waits up to 30 s, then Failed |
| `offline` | "The device is offline: unplug it and plug it back, or restart Wireless debugging" | waits up to 30 s, then Failed |
| `no permissions` (Linux) | "This computer may not open the device: add a udev rule for it, or add yourself to the plugdev group" | Failed |
| `recovery`, `sideload`, `bootloader`, `rescue` | "The device is in recovery mode" (etc.) | Failed |
| not seen | USB: "Not plugged in, or USB debugging is off (Settings › Developer options)". Windows adds "Windows may need the phone maker's USB driver." Wi-Fi: adb's own message, and "Pair it first: Settings › Pair with code…" when adb says it failed to authenticate | Failed |

`Ready` carries the round trip, so the status bar reads "Connected · USB · 4 ms" like SSH's "Connected · 38 ms".

On connect the app also reads the device's clock (`date +%s`, decision 7) and its Android version and features once.

### 6. Losing and finding the device again

The app keeps one `host:track-devices-l` stream open while any ADB Device is connected or followed. When the Device's transport leaves or stops being `device`:
- its tab turns Lost ("Connection lost · retrying"), as SSH;
- its Shell and every source of it end their stream; sources draw a `Disconnected` Break and say Reconnecting;
- nothing is polled: when adb shows the transport again as `device`, the Device turns On, its Files list again, and its sources carry on (decisions 8 and 9).

Over USB the app waits for as long as the Device is in use (an unplugged phone costs nothing). Over Wi-Fi it also sends `host:connect` again with the SSH backoff (1 s doubling to 30 s) and, as SSH, stops after 5 minutes and waits for Reconnect.

### 7. Logcat: what is run, and how its lines become columns

A Logcat runs, through `shell,v2,raw:`:

```
logcat -v threadtime -v year -v zone -b main,system,crash -T <count or time> [--uid=<uid>]
```

- `-v threadtime -v year -v zone`: `2026-12-15 10:07:10.123 +0700  4321  4398 I ActivityManager: Start proc …`. The year makes the time real (no 1972, and a log across New Year stays in order); the zone lets Resume By Time turn the last line's time into an instant (`resume.rs` needs an offset) and is dropped when the time is shown and compared, as for every file. The exact layout of the three modifiers is recorded by the spike (task 1.2) and kept as test lines.
- **Columns:** the built-in "logcat" Log Format reads these lines unchanged (its TIMESTAMP already takes `2026-12-15 10:07:10.123 +0700`, and a run of spaces in a template matches any run): TIMESTAMP, `pid`, `tid`, LEVEL (V D I W E F), MODULE (the tag), MESSAGE. A Logcat is read with that format by default (its file's Log Format choice is set to it when followed), whatever its name; the user can choose another as for any file. Lines that are not log lines (`--------- beginning of crash`) are kept as they are: Auto-detect reads them, with no time of their own.
- **Auto-detect** also learns the year form, so a saved `adb logcat -v year` file opens right without the format (task 4.2).
- **Buffers:** the ones ticked in Device Settings › Logcat (main, system, crash by default; events, radio; `kernel` and `security` are not offered). At least one must be ticked.
- **One app:** a package name in Device Settings › Logcat. The app reads its uid once per Run (`cmd package list packages -U <package>`) and passes `--uid`: the uid does not change when the app restarts, so lines keep coming after a crash and relaunch. Where `--uid` is not known (older Android; the spike notes which), the app falls back to `--pid=<pidof>`, run again with a `Restarted` Break each time the app's process changes, and says so. A package that is not installed: "com.example.shop is not installed on pixel-7".
- **Device's clock:** times are as the device wrote them, never moved to this computer's clock (the rule for every file). One Live Log Space follows one Device, so its lines are on one clock. On connect the app compares the device's clock with this computer's; when they differ by more than 5 s, Connection Details says "pixel-7's clock is 3 min 12 s behind this computer". Terminal results count lines by arrival, so they do not depend on the clocks.
- **Android 6 and older** (no `-v year`, no `--uid`): `-v threadtime` only, times in the placeholder year as for a logcat file today, no one-app choice; Connection Details says "Android 6: Logcat times have no year". A Logcat on those devices has no Resume By Time: a lost connection runs it again with `-T <Live Window>` and a Break "lines may be missing or repeated".

### 8. Logcat is a Remote Command written by a preset; one source for SSH and ADB

A Logcat behaves like a Remote Command in every way that matters: a command whose output is the log, Runs, a Break when it is run again, Pause held at the source (logd must not see a stalled reader), the Live Window, Restart, Resume By Time after a lost connection. `RemoteCommandSource` already does all of it, but over SSH only. So:

- **The transport is cut out.** `supervise` and `RemoteCommandSource` get a small trait instead of `RemoteHub` + `ServerStore` + `RemoteSession`: connect (or wait for) the place, `exec_stream(command)` giving `ExecEvent`s (stdout, stderr, exit), `is_closed`, end a run. `SshTransport` wraps what is there (no change of behaviour; the SSH tests are the check). `AdbTransport` runs on the adb server: "connected" is "the transport is `device`", `exec_stream` is `shell,v2,raw:`, ending a run is closing its socket (adbd hangs up the process: no orphan, unlike SSH's `signal TERM`), "lost" comes from track-devices.
- **The Logcat preset.** `PresetFields::Logcat { buffers, package, lines }` renders the command of decision 7; its first Run takes `-T <Live Window>`: logcat's buffers are small (thousands to a few hundred thousand lines) and the crash that made the user plug the phone in is often already in them. Resume By Time gives `-T <seconds>.<nanos>` from the last line's time and zone; `resume.rs` then drops the lines at that boundary already received, as for journalctl (it already counts identical lines). Restart on exit is always on for a Logcat (logcat ends only when logd restarts or the device goes): it runs again by time, with no Break when nothing was missed.
- **What the user sees:** the Logcat's name is `pixel-7:logcat` (`pixel-7:logcat · com.example.shop` with one app), not the long command; the command as run is in its tooltip and in Connection Details, as a preset's command is. In the app it is `Follow::Logcat(LogcatSpec { buffers, package })`, saved as `SourceSpec::Logcat { device, buffers, package }`: reopening the Log Space follows it again with what it read before, even if Device Settings changed since.
- **Changing it:** Edit… on a Logcat (as on a Remote File) changes its buffers and app in place: the Run ends, a Break "now reads main, crash · com.example.shop" is drawn, a new Run starts (a new Generation).

*Alternative:* a separate `LogcatSource` in log_core. Rejected: it would copy Runs, Restart, Pause and Resume By Time (about 600 lines of `live/command.rs`) and drift from them.

### 9. Device Files over ADB

- **List:** `sync:` LIST, or LIS2 where the device has `ls_v2` (sizes over 4 GB). A symlink to a folder (`/sdcard`) is shown and opened as a folder (STAT of its target). Files start in `/sdcard/` (as `Device::home()` already says).
- **Logcat row:** first in the list in every folder, not a file of the device: "logcat · main, system, crash" (and the app, when set). Ticking it and pressing Follow follows a Logcat; Open a copy is not offered on it. Its ⋯ menu: Follow in a Log Space, Logcat settings… (opens Device Settings at Logcat).
- **Not allowed:** LIST answers an unreadable folder with nothing, so the app STATs it first and says "pixel-7 does not let adb read /data/" instead of an empty list.
- **New folder / Delete:** `shell,v2,raw:` with `mkdir -p -- '<path>'`, `rm -f -- '<path>'`, `rmdir -- '<path>'` (a folder must be empty, as over SFTP). Paths are single-quoted with `'` written as `'\''` (log_core's `shell_quote`), so a name is never read as a command. stderr is the error shown.
- **Follow a file:** a Remote Command `tail -n <Live Window> -F '<path>'` on the device (toybox), shown as the file `pixel-7:/sdcard/app/log.txt`, not as a command. After a lost connection it goes on from the byte it reached when the file is at least that long (`tail -c +<offset+1> -F`), else from its start in a new Generation with a `Truncated` Break. No Rotated Files, Starting Time, Load more or Open in full (they need SFTP's offsets): those menu items are not shown for it.
- **Live Globs:** made by log_nsh from `list` and `follow`, so they work over ADB unchanged.

### 10. Transfers and APK install

- **Upload** (`adb push`): `sync:` SEND `<path>,0644`, DATA chunks of 64 KiB counted for progress, DONE with the file's time. **Download, Open a copy** (`adb pull`): `sync:` RECV through `Remote::read_file`; `download()` already writes a `.part` and renames. Cancel closes the socket.
- **Install APK…:** a Files toolbar icon on ADB Devices only, which picks one or more `.apk` files. Each is a Transfer "Install shop.apk" whose progress is the bytes sent, through `exec:cmd package install -r -S <size>` (or `abb_exec:package install`), ending "Installed" or the device's reason (`INSTALL_FAILED_VERSION_DOWNGRADE`). Android 6 and older: SEND to `/data/local/tmp/`, `pm install -r`, then delete it. A new `Remote::install(d, local, progress) -> Result<String, String>`; its default says the Device cannot install.
- Dropping an `.apk` on Files uploads it like any file (installing is always asked for by its own button).
- Over MCP, Install is a Transfer: it needs "Allow devices" and "Agents may use this Device", like Upload.

### 11. Device Shell and the Terminal

- **Device Shell:** `shell,v2,pty,TERM=xterm-256color:` with no command: the device's login shell in a PTY there. `ShellIn::Data` is a stdin packet, `ShellIn::Resize(cols, rows)` a window size packet, `ShellIn::Close` closes stdin. Devices without shell v2 (Android 6 and older): `shell:`, no resize. `shell_cwd` returns `None` (no folder following over ADB).
- **Terminal `!` and Terminal Commands:** `Remote::exec` through `shell,v2,raw:<command>`: stdout and stderr apart, and the exit status. Without shell v2: `shell:` with both mixed into stdout and no exit status (`None`), and the Terminal says once "pixel-7 (Android 6) gives no exit status". The device's shell is Android's `sh` (mksh, toybox): a Terminal Command written for bash may fail there; that is the user's script.
- **Remote Commands over ADB** (`pixel-7$ dumpsys battery` typed in the picker or Files' path field) run through the same source as a Logcat (decision 8), exactly as typed: the app adds no word to them. Whatever check SSH Remote Commands get against raising privileges applies here too, with `su` counted like `sudo` (`log_core/src/remote/command.rs` has the place for it, empty today).

### 12. One `Remote`, routed by Connection Type

`device::remote()` keeps its shape. What it holds by default becomes a small router: SSH Devices go to `SshRemote`, ADB Devices to `AdbRemote`, Serial and Telnet to an answer "not built yet". Tests still `set_remote(FakeRemote)` for all of them. `Device::supported()` is true for SSH and ADB; the `unsupported` card stays for Serial and Telnet.

Two `Remote` methods are added with defaults, so `SshRemote` does not change: `install` (decision 10) and `discover(kind) -> Result<Vec<Found>, String>` (the devices adb sees, for Settings; a stream of changes behind it). `Follow` gets `Logcat(LogcatSpec)`; `FakeRemote` learns it, plus scripted connect steps and found devices.

### 13. Saved data

- `device::Extra` (`devices.json`) gets `logcat_buffers: Vec<String>` (empty: main, system, crash) and `logcat_package: String`, both `serde(default)`.
- `saved.rs` `SourceSpec::Logcat { device, buffers, package }`; an older app skips a source it cannot read, as `remote-command-source` made sure.
- The ADB program setting is a new path kind of setting in `prefs.rs` (`Kind::Path`, shown as a text field with "Choose…").

## Risks / Trade-offs

- **[The protocol is not a public API]** → It has been stable for a decade, Android Studio, ddmlib and adbkit all speak it, and only long-lived services are used; the fake server tests pin what we rely on, and the env-gated tests catch a change on a real server.
- **[A second app holding `track-devices`]** costs nothing on the server: Android Studio does the same.
- **[`--uid` and `-T <epoch>` not on every Android]** → the spike notes from which version; older ones fall back (decision 7) and say so in Connection Details.
- **[Wireless debugging changes its port each time it is turned on]** → a Device saved by serial is found by adb's mDNS without the port; a Device saved by address only needs its port edited. Said in Settings under the Port field.
- **[logd drops lines when its buffer wraps while the device is away]** → Resume By Time cannot bring back what the device no longer holds; the Break says "reconnected, resumed from 10:42:07" and the count of lines held does not lie.
- **[Device clock jumps back]** (it synced its time while away) → as for journalctl: `resume.rs` stops dropping after 1,000 older lines and draws "device clock went back, lines may be repeated".
- **[A huge Logcat]** (`-b all` on a busy phone, hundreds of lines a second) → the same Live Window, Remote Cache and backpressure as a Remote Command; nothing new.
- **[`tail -F` missing or different in old toybox/busybox]** → the spike checks; fallback `tail -f`, and a file that is replaced then needs Restart.
- **[Linux udev, Windows drivers]** → named in the steps (decision 5); the app cannot fix them.
- **[Windows Cloud PC]** has no USB phone and may not reach a phone's Wi-Fi. Emulators need a GPU and nested virtualisation it lacks. ADB is then useful only for devices on the Cloud PC's network, or an adb server elsewhere through `ADB_SERVER_SOCKET` (see Open Questions).
- **[Archive order]** the `device-connection` delta modifies a requirement that `agent-group-mcp` does not touch; `logcat` and `adb-device` are new. No order needed.

## Migration Plan

- `devices.json`: new fields default to empty; an ADB Device saved before this change connects with what it has (serial, or address and port).
- Saved Log Spaces: nothing to migrate; `SourceSpec::Logcat` is new.
- `RemoteCommandSource` and `supervise` change their inputs, not their behaviour: the SSH Remote Command and Remote File tests must pass unchanged before ADB uses them (task 3.1).
- Rollback: remove the change; ADB Devices show `unsupported` again; a Log Space with a Logcat opens without it.

## Open Questions

- Should the adb server's address be a setting (next to ADB program), so the Windows Cloud PC can use the adb server of the user's own computer through an SSH tunnel? `ADB_SERVER_SOCKET` already works for someone who sets it in the environment.
- Should Add Device offer an "Add ADB Device…" that opens on the list of devices adb sees, rather than a new SSH Device switched to ADB?
- Should the Logcat's name show its full command instead of `pixel-7:logcat`, as a typed Remote Command does?
- Until Serial and Telnet are built, should "Connect with" still offer them (ticket 04's second question)? This change does not touch them.
- Is a Logcat of more than one app (several packages) worth it? `--uid` takes a list, so it would be cheap.
