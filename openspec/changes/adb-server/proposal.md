## Why

An ADB Device can only be reached through the adb server on this computer (ADR-0033). The user runs the app on a Windows 11 Cloud PC, which has no USB port and is not on the phone's Wi-Fi: there, no ADB Device can be reached at all. The phone is plugged into another machine (a laptop, a lab box), which the app can already reach as an SSH Device.

Other tools solve this by pointing the adb client at another server: scrcpy documents `ssh -L5038:localhost:5037` with `ADB_SERVER_SOCKET=tcp:localhost:5038` (scrcpy `doc/tunnels.md`), adbutils has `ANDROID_ADB_SERVER_HOST` and `ANDROID_ADB_SERVER_PORT` (its README notes `host.docker.internal` for Docker). ADR-0033 left the place for this: the client takes the server's address as a value.

The app-wide ADB settings are also thin next to Android Studio and adb itself. A server on another port can be set only through environment variables. Nothing shows whether adb's mDNS is on, which Wireless debugging needs (`adb server-status`: `mdns_enabled`, `mdns_backend`). A server that hangs cannot be restarted from the app, while Android Studio has "Restart ADB server" in Troubleshoot Device Connections. adb's own verbose log (`ADB_TRACE=all`, `log_absolute_path`) cannot be reached.

Decided by the user on 2026-12-19, after comparing Android Studio, adb, scrcpy, adbutils and pidcat (conversation; findings summarised in design.md).

## What Changes

- **Each ADB Device says which adb server it goes through**, in a new "adb server" part of its Settings: This Computer (the default, as today); **through an SSH Device** (the adb server of that machine, reached over the SSH Device's connection with a `direct-tcpip` channel to its `127.0.0.1:5037`); or **at an address** `host:port` (a server started with `adb -a`, with a warning that the channel is not encrypted). "Devices adb sees" lists the devices of that server and names it.
- **Through an SSH Device, the app does on that machine what it does here**: it starts adb there when no server answers (`adb start-server` run over SSH, found on that machine's PATH or Android SDK, or at the SSH Device's Variable `adb`), runs `adb pair` there, and compares versions there. At an address it starts nothing.
- **Losing the SSH Device** turns every ADB Device that goes through it to "Connection lost", naming the SSH Device. When the SSH Device is back, they are found again by themselves.
- **Settings › Live & remote › ADB** gets, next to ADB program: **adb server port** (empty: `ANDROID_ADB_SERVER_PORT` or 5037; `ADB_SERVER_SOCKET` still wins and is shown); a **status** line (program and version, the running server's version, mDNS on or off and its backend); **Restart adb server…**, which asks first and names what it drops; and **Restart with verbose log…** with **Open adb log**.
- **ADR-0033 is revised**: the app still never restarts or kills a server by itself, but does so when the user presses Restart and agrees.

Out of scope: Wi-Fi pairing by QR code, switching a USB device to Wi-Fi, "any USB device" Devices (`adb-wifi`); bug reports (`adb-bugreport`); a general "same machine" link between Devices (this change adds only the ADB Device's choice of SSH Device, see design decision 2); a reverse tunnel from a machine that has no SSH server; Screen.

Depends on `adb-logcat` (the `adb-device` capability and the adb client) and is independent of `adb-wifi` and `adb-bugreport`.

## Domain changes

- **Device** (ADB part): it also keeps which adb server it goes through: This Computer, an SSH Device, or an address.
- **Connect** (ADB part): connecting an ADB Device through an SSH Device connects that SSH Device first and shows its steps.
- ADR-0033 revised (Restart by the user; servers on other machines).

## Capabilities

### New Capabilities
(none)

### Modified Capabilities
- `adb-device`: "The adb server and the adb program" (a server per Device; Restart by the user), "ADB program setting" (port, status, restart, verbose log), "Devices adb sees, in Device Settings" (the server it lists), "Android devices in the Open picker" (a part per server that answers); new requirements for the adb server part of a Device, going through an SSH Device, a server at an address, and losing the SSH Device.

## Impact

- `crates/log_core/src/adb/`: `AdbServer` gets a way to open its connections (TCP to an address, or a `direct-tcpip` channel of an SSH session); `host:server-status` and `host:mdns:check` read; restart and verbose start of a server the user asked for.
- `crates/log_core/src/remote/`: open a `direct-tcpip` channel on an existing session (one per adb connection).
- `crates/log_nsh/src/device/`: `mod.rs` (the adb server of a Device, stored), `adb.rs` (the server per Device, starting adb on an SSH Device), `store.rs`.
- `crates/log_nsh/src/devices/settings.rs` (the adb server part), `prefs.rs`, `settings.rs` (Settings › Live & remote › ADB).
- Tests: the fake adb server reached through a fake SSH channel; `tests/devices_adb.rs` for the Settings part; env-gated test through the local sshd script (`project-remote-live-log-testing`).
- `CONTEXT.md` (**Device**, **Connect**), `docs/adr/0033-…`.
