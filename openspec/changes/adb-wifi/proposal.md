## Why

The ADB form covers Wi-Fi only for Android 11 and newer, and only with a pairing code (`adb-logcat`). Next to what other tools offer, three common cases are missing:

- **Pair with a QR code.** Android Studio's "Pair devices over Wi-Fi" offers a QR code next to the pairing code; on the phone it is one scan instead of reading two numbers off the screen and typing them.
- **Android 10 and older over Wi-Fi.** They have no Wireless debugging: the documented way is a USB cable once, `adb tcpip 5555`, then `adb connect <ip>:5555` (developer.android.com/tools/adb). scrcpy does it in one option, `--tcpip`, which finds the device's IP by itself. In the app the user must do it in a terminal and then type the address.
- **"Whichever phone is plugged in."** QA and support swap phones all day. adb has `-d` (the only USB device) and `-e` (the only emulator); scrcpy has `--select-usb` and `--select-tcpip`. In the app a Device is one serial or one address; a Device with neither works only when the server sees exactly one device of any kind.

Two smaller gaps: when pairing cannot find the connect port, the app does not say that adb's mDNS is off, the usual cause; and a device switched with `adb tcpip` talks over an unencrypted channel (Android Studio's privacy note) with nothing saying so.

Decided by the user on 2026-12-19 (conversation; see `adb-server` for the comparison of tools).

## What Changes

- **Pair with QR code…** next to Pair with code…: shows a QR code; when the phone scans it (Wireless debugging › Pair device with QR code), the app pairs, finds the connect address and fills Address and Port, as Pair with code does.
- **Switch to Wi-Fi** on an ADB Device reached over USB: puts the device's adbd on TCP port 5555, reads its Wi-Fi address, connects to it, and moves the Device to Wi-Fi, keeping its serial to check it is the same phone. It warns that this channel is not encrypted and lasts until the phone restarts. Works on any Android version; on 11 and newer the form suggests pairing instead.
- **Enter by hand gets two more choices: Any USB device and Any emulator.** Such a Device connects to the only USB device (or emulator) its server sees; with several it asks which, with none it says so. The status bar names the phone it used, and a different phone after a reconnect draws a Break naming it.
- **mDNS off** is said where it matters: after pairing, when the connect port is not found and the server reports mDNS off, the note says how to turn it on.
- **Unencrypted note** under a Wi-Fi address on port 5555 (the `adb tcpip` port), and after Switch to Wi-Fi.

Out of scope: a server on another machine, restart, status line (`adb-server`); bug reports (`adb-bugreport`); `adb reverse` / `forward`; Screen.

Depends on `adb-logcat`. Independent of `adb-server`; when both are in, everything here runs on the Device's own server (pairing by QR through an SSH Device pairs on that machine).

## Domain changes

- **Device** (ADB part): an ADB Device may be "any USB device" or "any emulator" of its server instead of one serial or address.

## Capabilities

### New Capabilities
(none)

### Modified Capabilities
- `adb-device`: "Which device a Device is" (any USB device, any emulator; a serial kept after Switch to Wi-Fi); new requirements for pairing with a QR code, Switch to Wi-Fi, the any-device choices in the form, mDNS off after pairing, and the unencrypted note.

## Impact

- `crates/log_core/src/adb/`: `tcpip:<port>` service; the device's Wi-Fi address from a shell command; pairing by QR (a service name and password, waiting for `_adb-tls-pairing` in `host:mdns:services`); `host:mdns:check`; picking the only USB device or emulator.
- `crates/log_nsh/src/device/`: `mod.rs` (`adb_any: Option<AnyUsb | AnyEmulator>`), `adb.rs` (transport choice, the Break on another phone), `store.rs`.
- `crates/log_nsh/src/devices/settings.rs` (QR dialog, Switch to Wi-Fi, two more choices in Enter by hand, notes), a QR code drawn in the app (`qrcode` crate or equivalent).
- Tests: fake adb server scripts for tcpip, QR pairing, several/no USB devices; `tests/devices_adb.rs`.
- `CONTEXT.md` (**Device**).
