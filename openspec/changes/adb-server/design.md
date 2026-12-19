## Context

What is there after `adb-logcat`:

- `log_core::adb::AdbServer { addr }` is read from `ADB_SERVER_SOCKET`, `ANDROID_ADB_SERVER_PORT`, else `127.0.0.1:5037`, once for the whole app. Every service opens its own TCP connection to it (this is how adb works: one connection per host service or transport).
- The `adb` program is found by `adb/program.rs` (ADB program setting, SDK, Homebrew, PATH) and run only for `start-server` and `pair`.
- Settings › Live & remote › ADB has only ADB program, with a line saying what was found (`device::adb::found_line`).
- SSH Devices keep one session each (`RemoteHub`), with Route and Jump Servers, reconnect with backoff and a five-minute limit.
- The Device model decision of 2026-12-15 (one Connection Type per Device, a "same machine" link between Devices) has no code yet.

What other tools offer, from their own docs (read 2026-12-19):

| Tool | Server elsewhere | Port | Restart | Diagnostics |
|---|---|---|---|---|
| adb | `ADB_SERVER_SOCKET` | 5037, `ANDROID_ADB_SERVER_PORT` | `kill-server`, `start-server` | `ADB_TRACE=all`, `server-status` (`mdns_enabled`, `mdns_backend`, `log_absolute_path`) |
| scrcpy | `ADB_SERVER_SOCKET=tcp:localhost:5038` + `ssh -CN -L5038:localhost:5037`; warns the client–server channel is not encrypted | via adb | via adb | — |
| adbutils | `ANDROID_ADB_SERVER_HOST` (Docker: `host.docker.internal`) | `ANDROID_ADB_SERVER_PORT` | — | — |
| Android Studio | — | — | Troubleshoot Device Connections › Restart ADB server | Connection Assistant |

## Goals / Non-Goals

**Goals:**
- An ADB Device reachable when its phone is plugged into another machine the app reaches over SSH, with every feature of `adb-logcat` and `adb-files` working the same.
- A server at an address, for a lab or a Docker host, with its risk said.
- Every app-wide adb setting the docs above show as needed in practice, in Settings, with the state the app sees.
- A way out of a hung server that the user chooses, without the app ever taking Android Studio's devices by itself.

**Non-Goals:**
- A general "same machine" link (decision 2).
- A reverse tunnel opened from the phone's machine to the Cloud PC: the app cannot start it; the user may run `ssh -R` and use "at an address".
- Encrypting the "at an address" channel.
- Choosing a server per Live Log Space instead of per Device.

## Decisions

### 1. The adb server is chosen per Device, not for the whole app

A Live Log Space may follow several Devices (ADR-0031): a phone on this computer and a phone on lab-box can be read on one timeline. An app-wide address could not do that. So each ADB Device keeps `adb_server`: `Local` (default, and what every Device saved before this change reads as), `Ssh { device }` or `Address { host, port }`. The app-wide port setting changes only what `Local` means.

### 2. "Through an SSH Device" is the ADB Device's own field, not the general link

The 2026-12-15 model has a "same machine" link between Devices that would also say this. It has no code and its other uses (sidebar grouping, shared address, Screen's tunnel) are not designed. This change stores the SSH Device by name in the ADB Device, as Route stores a Jump Server. When the general link is built, it can read this field as the link; renaming or deleting the SSH Device updates or blocks it as Jump Servers are (deleting is refused while an ADB Device goes through it, naming them).

### 3. A `direct-tcpip` channel per adb connection, on the SSH Device's session

The adb client opens a connection per service. Through an SSH Device each one is a `direct-tcpip` channel to `127.0.0.1:<port>` on that machine (port: 5037, or that SSH Device's Variable `adb_port`), on the session the SSH Device already has, so its Route, Jump Servers, keys and reconnect apply. No local listening port is opened, so nothing else on the Cloud PC can use the tunnel.

Rejected: a local forward `127.0.0.1:N → remote:5037` as scrcpy does (any program on this computer could use it; one more port to pick); running `adb` over SSH exec for each call (ADR-0033's reasons against the program apply, plus one process per call on the far side).

If the SSH server refuses forwarding (`AllowTcpForwarding no`), connecting says "lab-box does not allow port forwarding (AllowTcpForwarding in its sshd_config), so its adb server cannot be reached" and stops.

### 4. Starting adb on the SSH Device

When the channel cannot connect, the app runs over SSH exec, on that machine, in its login shell: the SSH Device's Variable `adb` if set, else `adb`, else `$ANDROID_HOME/platform-tools/adb`, `$ANDROID_SDK_ROOT/platform-tools/adb`, `~/Android/Sdk/platform-tools/adb`, `~/Library/Android/sdk/platform-tools/adb`, the first that answers `version`, with `start-server`. The steps say "Started adb 1.0.41 on lab-box (~/Android/Sdk/platform-tools/adb)". None found: "adb was not found on lab-box. Install Android SDK Platform-Tools there, or set the Variable adb of lab-box to its path." A Windows SSH Device (OpenSSH for Windows) is left to the spike (task 1.2): if `cmd`'s `where adb` and `%LOCALAPPDATA%\Android\Sdk\platform-tools\adb.exe` are enough, they are tried; otherwise only the Variable `adb`.

`adb pair` through an SSH Device runs the same way, with the version check against that server. Nothing else is run there.

### 5. A server at an address

`Address { host, port }` connects over plain TCP and never starts anything. Its Settings say under the field: "The adb server there must be started with `adb -a nodaemon server start`. Everything between this computer and it, files and pairing codes included, is not encrypted: prefer an SSH Device on a network you do not trust." Pairing is greyed there ("Pair on the machine that runs the adb server").

### 6. The port setting

Settings › Live & remote › ADB › adb server port: empty by default. Order: `ADB_SERVER_SOCKET`, then this setting, then `ANDROID_ADB_SERVER_PORT`, then 5037. When an environment variable decides, the field shows it greyed with "Set by ADB_SERVER_SOCKET". A port that is not this computer's default also passes `-P <port>` when the app starts a server.

### 7. Status from the server, not from running adb

The status line is read from the running server: `host:version`, and `host:server-status` where the server has it (newer platform-tools; the spike says from which version and the layout it returns), for `mdns_enabled`, `mdns_backend`, `log_absolute_path`; else `host:mdns:check`. It reads e.g. "/…/platform-tools/adb · 1.0.41 · server 1.0.41 running on port 5037 · mDNS on (openscreen)". mDNS off adds: "Wireless debugging needs it: set ADB_MDNS=1 and restart the adb server."

### 8. Restart, only when the user asks

"Restart adb server…" asks: "Restart the adb server? Every program using it (Android Studio, scrcpy, other terminals) loses its devices for a few seconds; Logcats in this app go on by themselves." On yes: `adb kill-server` (the program found, `-P` as above), then `adb start-server`, then the app finds its devices again like after any lost server. It is offered for This Computer in Settings, and on a Device whose server is through an SSH Device in that Device's adb server part ("Restart adb server on lab-box…"). Never for an address. The app never restarts by itself, as before.

"Restart with verbose log…" asks the same, then starts the server with `ADB_TRACE=all`; "Open adb log" opens `log_absolute_path` (from status, or adb's default per OS) as a file in a Static Log Space, or downloads it from the SSH Device. The verbose server stays until the next restart; the status line says "verbose log on".

This revises ADR-0033 ("never restarts a server it did not start"): it stays true for anything the app does by itself.

### 9. Losing the SSH Device

The ADB Device's connection depends on the SSH session. When it is lost, the ADB Device turns to "Connection lost · lab-box is not reachable" and its sources draw a Break as for a lost device. When the SSH Device reconnects (its own backoff and limit), the app tracks devices again and the ADB Device carries on as in "Losing and finding an ADB Device again". Connecting an ADB Device connects its SSH Device first, its steps shown above.

## Risks / Trade-offs

- [Many channels on one SSH session: one per adb service, and a long-lived one for `track-devices-l`] → spike the number used while following two Logcats, Files and a Shell; check whether OpenSSH's `MaxSessions` counts `direct-tcpip` (it is meant for sessions, not forwards) and what a server with a low limit answers.
- [Logcat at high rates through SSH, possibly through a Jump Server] → measure lines per second against USB (adb-logcat task 9.7) and note it; no app-side change unless it falls below what a busy phone writes.
- [APKs and pulls of hundreds of MB through two hops] → Transfers already show speed; no extra warning.
- [`server-status` not on older servers] → `host:mdns:check` fallback, and the line leaves out what it cannot read.
- [Restart drops another tool's devices] → only on the user's press, after a question naming it.
- [The far machine's adb is another version than this computer's] → irrelevant: only the far server and the far program meet.

## Migration Plan

Devices saved before this change have no `adb_server` and read as `Local`. Nothing else changes for them.

### 10. The Open picker lists one part per server that answers

Decided by the user on 2026-12-19. The Open picker's "Android devices" part stays for This Computer. Each other server that an ADB Device goes through and that answers gets its own part, titled "Android devices on lab-box" or "Android devices at 10.0.0.9:5037", with the same rows and "Follow logcat". A server through an SSH Device is listed only while that SSH Device is connected: the picker does not connect it by itself. "Follow logcat" on such a row uses the saved ADB Device with that serial on that server, or saves a new one going through the same server.

## Open Questions

(none)
