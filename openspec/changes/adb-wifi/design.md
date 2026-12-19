## Context

After `adb-logcat`: an ADB Device keeps `adb_serial`, `host` and `port`. Reaching it goes, in order, by the serial's transport, by the Wi-Fi transport adb found for that serial, by the address (asking adb to connect), and with neither only when adb sees exactly one device. Pair with code… runs `adb pair` and fills Address and Port from `_adb-tls-connect` in mDNS. Enter by hand is a two-way switch, USB (Serial) or Wi-Fi (Address, Port).

Reference behaviour (read 2026-12-19): adb `-d`/`-e` and the error "more than one device/emulator"; `adb tcpip 5555` + `adb connect` for Android 10 and lower, needing USB first; `adb mdns check`; scrcpy `--select-usb`, `--select-tcpip`, `--tcpip` (finds the IP, enables tcpip, connects; `+` forces a reconnect); Android Studio "Pair device with QR code"; Android Studio's note that `adb tcpip` traffic is not encrypted.

## Goals / Non-Goals

**Goals:** every way of reaching a phone over Wi-Fi that Android documents, from the form, without a terminal; a Device that stands for "the phone plugged in now".

**Non-Goals:** "any Wi-Fi device" (scrcpy's `--select-tcpip`): a Wi-Fi device is reached on purpose, by address or pairing, so the case does not come up in this app's form. Choosing among several by model name.

## Decisions

### 1. QR pairing as Android Studio does it

The app makes a service name (`log_nsh-<6 random letters>`) and a password (10 random characters), shows a QR code of `WIFI:T:ADB;S:<name>;P:<password>;;`, and polls `host:mdns:services` every second for a `_adb-tls-pairing._tcp` service with that name. When it appears, it pairs with that address and port and the password (as Pair with code: `adb pair`, with the version check), then looks up `_adb-tls-connect` and fills Address and Port. The dialog closes itself with the result. Two minutes without a scan: "No phone scanned the code. On the phone: Wireless debugging › Pair device with QR code." The password is never stored or logged. The spike (task 1.1) confirms the QR text and the service name against a phone and Android Studio's own; if they differ, the phone's behaviour wins.

Through an SSH Device (`adb-server`), mDNS is that machine's: the phone must be on that machine's network, which the dialog says.

### 2. Switch to Wi-Fi

Offered on a USB-reached ADB Device that is connected. Steps, each shown:
1. Read the Wi-Fi address on the phone: `ip -f inet addr show wlan0`, else the `src` of `ip route get 1.1.1.1`; none → "pixel-7 has no Wi-Fi address: connect it to Wi-Fi first".
2. `tcpip:5555` on its transport; the phone's adbd restarts on TCP.
3. `host:connect:<ip>:5555`, waiting up to 10 s for the transport to come up.
4. Save `host = ip`, `port = 5555`, keep `adb_serial` (so reaching by address checks it is the same phone, as "Which device a Device is" already says), set the form to Wi-Fi.

The result note: "pixel-7 is now on Wi-Fi at 192.168.1.20:5555. You can unplug it. This channel is not encrypted, and the phone stops listening when it restarts: Switch to Wi-Fi again then." On Android 11 and newer the button's tooltip says Pair with code or QR is the encrypted way; the button stays.

### 3. Any USB device, Any emulator

Enter by hand becomes a four-way choice: USB (Serial), Wi-Fi (Address, Port), Any USB device, Any emulator. The last two clear the serial and address and store `adb_any`. Reaching such a Device picks, among the server's devices in state `device` (or waiting for authorization), the ones whose transport is USB (or emulator: serial `emulator-*` or `devices -l` showing an emulator product). One → used. None → "No USB device is plugged in" (or "No emulator is running"). Several → the connect steps ask "Which one?" with a row per device; the choice is for this connection only.

The status bar and the Device's tab say the phone used ("Any USB · Pixel 7 (R58N123ABC)"). Device Variables and Logcat defaults are the Device's, whatever phone. When a reconnect finds another phone than before, each source draws a Break "now Galaxy Tab (R52T…)" before its lines; the Logcat does not resume by time across phones (it starts from that phone's buffer, as a first read).

The name a new such Device gets is "any-usb" / "any-emulator".

### 4. mDNS off

After `adb pair` succeeds and `_adb-tls-connect` is not found within the wait, the app reads `host:mdns:check`. If it says mDNS is unavailable, the note says: "adb's mDNS is off, so it cannot find the phone's connect port. Set ADB_MDNS=1 and restart the adb server, or type the Address and Port that Wireless debugging shows." (`adb-server`, when built, adds a Restart button next to it.)

### 5. Unencrypted note

Under the Wi-Fi Address and Port, when the port is 5555: "Port 5555 is the one `adb tcpip` opens. That channel is not encrypted; Android 11 and newer can pair instead." Not shown for other ports (Wireless debugging's random ports are paired, TLS).

## Risks / Trade-offs

- [The QR text or service type differs between Android versions] → spike on Android 11 and 16 emulators and one phone; keep the pairing code path.
- [Vendor ROMs name the Wi-Fi interface otherwise (`wlan1`, `swlan0`)] → `ip route get` fallback; then the failure says to type the address.
- [Any USB device reads lines of a phone the user did not mean] → the status bar and a Break always name the phone; several phones always ask.
- [`tcpip` on a phone that is also reached over Wi-Fi by pairing] → the button is only on USB-reached Devices.

### 6. Switch to Wi-Fi is not on the Open picker's rows

Decided by the user on 2026-12-19. Switch to Wi-Fi changes how a saved Device is reached, so it is offered only in that Device's Settings and its tab. The Open picker's rows keep only the App field and "Follow logcat".

## Open Questions

(none)
