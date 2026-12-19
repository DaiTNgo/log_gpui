# 0033. ADB Goes Through The Local adb Server; The adb Program Only Starts It And Pairs

> **Revised 2026-12-19 (OpenSpec `adb-server`, not built yet):** each ADB Device names its adb server: This Computer (as below), the server of a machine reached through an SSH Device (one `direct-tcpip` channel per adb connection on that Device's session, adb started and paired there over SSH), or a server at an address (plain TCP, nothing started there). The app still never stops or restarts a server by itself, but runs `adb kill-server` and `adb start-server` when the user presses Restart adb server… and agrees, which may drop other tools' devices. The rest stands.

## Context

An ADB Device (an Android phone, tablet, TV box or emulator) must be read over USB, over Wi-Fi and from an emulator, on macOS, Windows and Linux, while Android Studio is often open and using the same phone. There are three ways to reach a device:

1. Run the `adb` program for each thing (`adb devices`, `adb -s <serial> logcat`, `adb shell`) and read what it prints.
2. Speak, over a TCP socket, the protocol the `adb` program itself speaks to the adb server (AOSP `packages/modules/adb`: `SERVICES.TXT`, `protocol.txt`).
3. Speak to the device directly: open the USB device and hold RSA keys ourselves.

Running `adb` for each call means polling the device list, a process for every call, a console window to hide on Windows, and, worst, an `adb` of another version than the running server kills that server and starts its own, so Android Studio and the app take turns dropping each other's devices. Our own USB stack would fight the server that already owns the USB devices and the user's keys (`~/.android/adbkey`), and on Windows would need a driver per phone.

The spike of `adb-logcat` (2026-12-17, Android 16 emulator, adb 1.0.41) recorded every service used here; the `adb_client` crate was looked at and not used (synchronous, no window size, its own RSA stack).

## Decision

**The app talks to the adb server already running on this computer** over its local protocol, at `127.0.0.1:5037` unless `ADB_SERVER_SOCKET` or `ANDROID_ADB_SERVER_PORT` says otherwise, whatever version that server is. It uses `host:track-devices-l` to learn of devices coming and going (never polling), `host:transport:<serial>` to reach one, shell protocol v2 to run commands with stdout, stderr and the exit status apart, and later `sync:` for files.

**The `adb` program is run only to start a server when none answers (`adb start-server`) and to pair (`adb pair`).** It is found under the ADB program setting, the Android SDK (`ANDROID_HOME`, `ANDROID_SDK_ROOT`, the SDK's usual folder per OS), Homebrew's folders on macOS, then `PATH`. The app never runs `adb kill-server`, never restarts a server it did not start, asks before pairing with a program whose version differs from the running server, and ships no `adb` of its own. What pairing leaves to look up, the device's connect port, is read from the server (`host:mdns:services`), not by running `adb mdns services`.

**The server's address is a value handed to the client**, so a later change can hand it the local end of an SSH tunnel to the adb server of another machine.

## Considered Options

- **Run `adb` for each call**: least code at first, but the device list, the Android Studio conflict and Windows console windows each push toward the protocol in the end.
- **Our own USB stack and keys**: fights the server for the device; Windows drivers.
- **Ship an `adb`**: a fixed version is almost always another version than Android Studio's, which is the conflict this decision avoids. Only worth it, if ever, as the last fallback after every other place.
- **The `adb_client` crate**: speaks the same protocol but is synchronous, tracks without `-l`, has no window size and brings its own RSA stack.

## Consequences

- A few hundred lines of protocol client in `log_core/src/adb/`, tested against a fake server that replays recorded bytes, and against an emulator in env-gated tests.
- The protocol is not a public API; it has been stable for a decade and Android Studio, ddmlib and adbkit rely on it. The fake server pins what the app relies on.
- With no server running and no `adb` found, ADB cannot work; the app says so in one sentence and points to the setting.
- Android Studio keeps its devices while the app reads them, and the reverse.
