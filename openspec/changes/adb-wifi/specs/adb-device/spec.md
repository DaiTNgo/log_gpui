## MODIFIED Requirements

### Requirement: Which device a Device is
An ADB Device SHALL be one serial, one address, any USB device of its server, or any emulator of its server. One with a serial or an address SHALL be reached, in this order: by the adb transport with its serial; by the Wi-Fi transport adb found by itself for that serial; by its address and port, asking adb to connect to it when needed. When it is reached by address and a serial is saved, the app SHALL check the device's serial and SHALL refuse a device whose serial differs, naming both. One that is any USB device (or any emulator) SHALL be reached by the only USB device (or emulator) its server sees; with none it SHALL fail with "No USB device is plugged in" (or "No emulator is running"); with several the connect steps SHALL ask which one, for this connection only. The status bar SHALL name the phone used ("Any USB · Pixel 7 (R58N123ABC)"), and when a reconnect reaches another phone than before, each source SHALL draw a Break naming it and SHALL read that phone from its buffer, not resume by time. A Device with neither serial nor address nor "any" SHALL connect only when adb sees exactly one device, and SHALL say which one it used.

#### Scenario: Another phone took the address
- **WHEN** "pixel-7" (serial R58N123ABC, address 192.168.1.20:5555) is connected and the device at that address has serial 9A1B2C
- **THEN** connecting fails with "192.168.1.20:5555 is another device (serial 9A1B2C), not pixel-7 (R58N123ABC)" and nothing of that device is read

#### Scenario: Wireless debugging with no address
- **WHEN** "pixel-7" has only its serial, is paired and on the same Wi-Fi with Wireless debugging on, and no cable is plugged
- **THEN** it is reached over Wi-Fi and the status bar says Wi-Fi

#### Scenario: QA swaps phones
- **WHEN** "any-usb" is any USB device, its Logcat is followed on a Pixel 7, and the user unplugs it and plugs in a Galaxy Tab
- **THEN** a Break "now Galaxy Tab (R52T…)" is drawn and the Galaxy Tab's lines follow it

#### Scenario: Two phones plugged in
- **WHEN** the user connects "any-usb" while a Pixel 7 and a Galaxy Tab are plugged in
- **THEN** the connect steps ask "Which one?" with both, and the one picked is read

## ADDED Requirements

### Requirement: Any USB device and Any emulator in the form
"Enter by hand" in Device Settings of an ADB Device SHALL offer four choices: USB (Serial), Wi-Fi (Address and Port), Any USB device, and Any emulator. Choosing one of the last two SHALL clear the serial and the address, and the line under the list SHALL say "Any USB device" or "Any emulator". A new Device given one of them SHALL be named "any-usb" or "any-emulator" while its name is still the one a new Device gets.

#### Scenario: Make a Device for any phone
- **WHEN** the user adds an ADB Device, opens Enter by hand and picks Any USB device
- **THEN** Serial, Address and Port are not shown, the name is "any-usb", and Add saves it with no serial

### Requirement: Pairing with a QR code
Device Settings of an ADB Device SHALL have "Pair with QR code…" next to "Pair with code…". It SHALL show a QR code and the words "On the phone: Developer options › Wireless debugging › Pair device with QR code". When the phone scans it, the app SHALL pair with it, look up its connect address as Pair with code does, fill Address and Port, and close with the same result sentence. The password in the code SHALL NOT be stored or logged. After two minutes without a scan it SHALL say "No phone scanned the code." with Try again. The version check of Pair with code SHALL apply.

#### Scenario: Scan to pair
- **WHEN** the user presses Pair with QR code… and scans it with a Pixel 7 on the same Wi-Fi
- **THEN** the dialog closes with "Paired with 192.168.1.20. Address and Port are filled from what adb found: 192.168.1.20:40123"

### Requirement: Switch to Wi-Fi
An ADB Device connected over USB SHALL offer "Switch to Wi-Fi" in its Settings and its tab. It SHALL read the phone's Wi-Fi address, put its adb on TCP port 5555, connect to it, save the address and port 5555 while keeping the serial, and show the form on Wi-Fi, each step shown. The result SHALL say "pixel-7 is now on Wi-Fi at 192.168.1.20:5555. You can unplug it. This channel is not encrypted, and the phone stops listening when it restarts: Switch to Wi-Fi again then." A phone with no Wi-Fi address SHALL fail with "pixel-7 has no Wi-Fi address: connect it to Wi-Fi first". On Android 11 and newer its tooltip SHALL say that pairing is the encrypted way. The Open picker's Android devices rows SHALL NOT offer it.

#### Scenario: Old phone, no Wireless debugging
- **WHEN** "galaxy-s9" (Android 10) is connected over USB and on Wi-Fi, and the user presses Switch to Wi-Fi
- **THEN** it is connected at its address on port 5555, Address and Port are saved, and after unplugging the cable its Logcat goes on over Wi-Fi

### Requirement: Saying why the connect port was not found
When pairing succeeds but the phone's connect address is not found, the app SHALL ask the adb server whether its mDNS works; when it does not, the result SHALL say "adb's mDNS is off, so it cannot find the phone's connect port. Set ADB_MDNS=1 and restart the adb server, or type the Address and Port that Wireless debugging shows."

#### Scenario: mDNS off
- **WHEN** the server runs with mDNS off and the user pairs a phone
- **THEN** the result says the mDNS sentence and nothing is filled

### Requirement: The unencrypted note on port 5555
Under Address and Port of an ADB Device on Wi-Fi with port 5555, Device Settings SHALL say "Port 5555 is the one `adb tcpip` opens. That channel is not encrypted; Android 11 and newer can pair instead." It SHALL NOT be shown for other ports.

#### Scenario: Paired device
- **WHEN** an ADB Device on Wi-Fi has port 40123 filled by pairing
- **THEN** no unencrypted note is shown
