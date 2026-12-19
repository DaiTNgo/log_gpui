## MODIFIED Requirements

### Requirement: The adb server and the adb program
The app SHALL reach each ADB Device through the adb server that Device names (see "The adb server of an ADB Device"). For This Computer that server is at `127.0.0.1` on the port Settings › Live & remote › ADB gives (by default 5037), unless `ADB_SERVER_SOCKET` says otherwise, whatever version that server is. When no server answers on This Computer or on an SSH Device, the app SHALL start one by running the `adb` program there (`adb start-server`) and SHALL say so in the connect steps. The app SHALL NOT stop or restart a server by itself, and SHALL do so only when the user presses Restart and agrees. The app SHALL NOT ship an `adb` program of its own.

#### Scenario: Android Studio's server is running
- **WHEN** Android Studio's adb server (1.0.40) runs, the app found `adb` 1.0.41, and the user follows the Logcat of "pixel-7"
- **THEN** the app uses the running server, does not start another one, and Android Studio keeps its devices

#### Scenario: No server yet
- **WHEN** no adb server runs and the user connects "pixel-7"
- **THEN** the steps say "Started adb 1.0.41 (/Users/dnt/Library/Android/sdk/platform-tools/adb)" before "Found Pixel 7 (R58N123ABC) over USB"

#### Scenario: Never by itself
- **WHEN** the server stops answering for a minute while "pixel-7" is followed
- **THEN** the app waits and connects again when it answers, and does not run `adb kill-server`

### Requirement: ADB program setting
Settings › Live & remote SHALL have, under a heading "ADB":
- **ADB program**: a path, empty by default, with "Choose…". Empty SHALL mean the app finds the program by itself.
- **adb server port**: a number, empty by default. Empty SHALL mean `ANDROID_ADB_SERVER_PORT`, else 5037. When `ADB_SERVER_SOCKET` or `ANDROID_ADB_SERVER_PORT` decides, the field SHALL be greyed with "Set by <variable>". A server the app starts SHALL be started on that port.
- **Status**: one line saying the program's path and version, the running server's version and port, and whether adb's mDNS is on and its backend, read from the running server (`host:server-status`, else `host:mdns:check`), or that none was found. With mDNS off it SHALL add "Wireless debugging needs it: set ADB_MDNS=1 and restart the adb server."
- **Restart adb server…** and **Restart with verbose log…** (see "Restarting the adb server"), and **Open adb log**.

#### Scenario: Found by itself
- **WHEN** ADB program is empty and the app found `adb` 1.0.41 in the SDK while a 1.0.41 server runs with mDNS on
- **THEN** the status reads "Found /Users/dnt/Library/Android/sdk/platform-tools/adb · 1.0.41 · server 1.0.41 running on port 5037 · mDNS on (openscreen)"

#### Scenario: Port set by the environment
- **WHEN** the app was started with `ANDROID_ADB_SERVER_PORT=5038`
- **THEN** adb server port shows 5038 greyed with "Set by ANDROID_ADB_SERVER_PORT", and the app reaches the server on 5038

### Requirement: Devices adb sees, in Device Settings
Device Settings of an ADB Device SHALL list, as they come and go, the devices the Device's adb server sees, one row each with the model, the serial, how it is reached and its state in words (connected, waiting for you to allow USB debugging, offline, no permissions, recovery). The list's title SHALL name that server when it is not This Computer ("Devices adb sees on lab-box", "Devices adb sees at 10.0.0.9:5037"). A click on a row SHALL fill the Device's serial (and clear its Wi-Fi address, since a Device is reached by one of the two), and its name while the name is still the one a new Device gets. The list SHALL come first in the ADB form, under Name and the adb server part; the row the form points at SHALL be marked (a check and the accent), and a line under the list SHALL say what the form connects to ("Serial R58N123ABC", or "Address 192.168.1.20:5555", or that nothing is picked). "Enter by hand" SHALL reveal a two-way switch: USB shows only Serial, Wi-Fi shows only Address and Port, never both; changing the switch clears the side that is hidden. A Device saved with an address opens in Wi-Fi, one saved with a serial in USB. Port SHALL be asked only over Wi-Fi, and a USB Device SHALL NOT be refused for lacking one. When adb is missing or its server cannot be reached, the list SHALL show adb's words with how to fix it for that server (on This Computer: install Platform-Tools or set Settings › Live & remote › ADB program, named, not linked, in the Add Device dialog; on an SSH Device: install Platform-Tools there or set its Variable `adb`; at an address: start the server there with `adb -a`) and a "Try again" button.

#### Scenario: Enter a Wi-Fi device by hand
- **WHEN** the user opens "Enter by hand" on a new ADB Device and switches to Wi-Fi
- **THEN** Address and Port (5555) are shown and Serial is not; typing an address and a port of 70000 is refused with "Port is a number from 1 to 65535"; switching to USB clears the address

#### Scenario: Settings of a Device saved over Wi-Fi
- **WHEN** the user opens Settings of an ADB Device saved with address 192.168.50.20 and port 5556
- **THEN** Enter by hand shows Wi-Fi with that address and port, no Serial, and the line under the list says "Address 192.168.50.20:5556"

#### Scenario: adb is not installed
- **WHEN** adb cannot be found on This Computer and the user opens the ADB form
- **THEN** the list shows "adb was not found…", the fix naming Settings › Live & remote › ADB program, and "Try again"; once adb answers the list fills by itself

#### Scenario: Pick the phone just plugged in
- **WHEN** the user adds a Device, switches "Connect with" to ADB, and plugs in a Pixel 7
- **THEN** a row "Pixel 7 · R58N123ABC · USB · connected" appears without pressing anything, and a click on it sets Serial to `R58N123ABC` and the name to "pixel-7"

#### Scenario: A phone on lab-box
- **WHEN** the user sets adb server to "Through lab-box" and a Pixel 7 is plugged into lab-box
- **THEN** the list is titled "Devices adb sees on lab-box" and shows "Pixel 7 · R58N123ABC · USB · connected"

### Requirement: Android devices in the Open picker
The Open picker SHALL have a part "Android devices", shown when This Computer's adb server answers or an ADB Device going through it is saved, and one more part for each other adb server that an ADB Device goes through and that answers, titled "Android devices on lab-box" or "Android devices at 10.0.0.9:5037". A server through an SSH Device SHALL be listed only while that SSH Device is connected; the picker SHALL NOT connect it by itself. Each part SHALL list, as they come and go and without polling the devices, one row per device its server sees, with its model, how it is reached (USB, Wi-Fi, Emulator), its state in words, an App field and "Follow logcat". A saved ADB Device of that server that adb does not see SHALL be listed greyed as "not plugged in". "Follow logcat" SHALL, in order: use the saved ADB Device of that server whose serial is the device's, or else save a new ADB Device named after the model with that serial, going through the same server; connect it, showing its steps on the row; and follow its Logcat, with that Device's buffers and the row's app, into the picker's target Live Log Space (a new one named after the Device by default). A device waiting for USB debugging to be allowed SHALL say "Allow USB debugging on the phone: unlock it and tap Allow" on its row and SHALL go on by itself once allowed. When a server sees no device, its part SHALL say "adb sees no device. Plug one in with USB debugging on, or pair one over Wi-Fi."

#### Scenario: First phone ever
- **WHEN** no ADB Device is saved, the user plugs in a Pixel 7 with USB debugging allowed, opens the Open picker and presses "Follow logcat" on "Pixel 7 · USB · connected"
- **THEN** the ADB Device "pixel-7" (serial R58N123ABC) is saved, and a new Live Log Space "pixel-7" reads `pixel-7:logcat`, with no other step

#### Scenario: Phone not allowed yet
- **WHEN** the user presses "Follow logcat" on a phone that still asks "Allow USB debugging?"
- **THEN** the row says "Allow USB debugging on the phone: unlock it and tap Allow", and when the user taps Allow on the phone the Logcat is followed with no further press

#### Scenario: Known phone
- **WHEN** the ADB Device "pixel-7" with serial R58N123ABC is saved and the user presses "Follow logcat" on that phone's row
- **THEN** no new Device is saved, and "pixel-7" is connected and its Logcat followed

#### Scenario: A second phone on lab-box
- **WHEN** "pixel-7" goes through the connected SSH Device "lab-box", and a Galaxy Tab is also plugged into lab-box
- **THEN** the picker shows a part "Android devices on lab-box" with both, and "Follow logcat" on the Galaxy Tab saves "galaxy-tab" going through lab-box

#### Scenario: SSH Device not connected
- **WHEN** "lab-box" is not connected and the user opens the Open picker
- **THEN** there is no part for lab-box, and lab-box is not connected

## ADDED Requirements

### Requirement: The adb server of an ADB Device
Device Settings of an ADB Device SHALL have, under Name, an "adb server" part with three choices: **This Computer** (the default), **Through an SSH Device** (with a list of saved SSH Devices), and **At an address** (`host` and `port`, port 5037 by default). A Device saved before this part existed SHALL read as This Computer. Deleting an SSH Device that an ADB Device goes through SHALL be refused, naming those ADB Devices; renaming it SHALL update them. The Device's tab, its status bar and the Devices dock SHALL say the server when it is not This Computer ("adb · USB · R58N123ABC on lab-box").

#### Scenario: Default
- **WHEN** the user adds an ADB Device and does not open the adb server part
- **THEN** it goes through This Computer's server, as before

#### Scenario: Delete the SSH Device in use
- **WHEN** "pixel-7" goes through "lab-box" and the user deletes "lab-box"
- **THEN** it is refused with "pixel-7 reaches its adb server through lab-box: change it first"

### Requirement: Going through an SSH Device
An ADB Device going through an SSH Device SHALL reach that machine's adb server over the SSH Device's own connection, one forwarded channel per adb connection to `127.0.0.1` at port 5037 (or the SSH Device's Variable `adb_port`), opening no port on this computer. Connecting it SHALL connect the SSH Device first, with its Route and sign-in, and show its steps. When no server answers there, the app SHALL start one by running, over SSH, the SSH Device's Variable `adb` if set, else the first `adb` that answers `version` among PATH and the Android SDK's usual folders on that machine, with `start-server`; none found SHALL say "adb was not found on lab-box. Install Android SDK Platform-Tools there, or set the Variable adb of lab-box to its path." When the SSH server refuses forwarding the app SHALL say "lab-box does not allow port forwarding (AllowTcpForwarding in its sshd_config), so its adb server cannot be reached". Logcat, Terminal, Remote Commands, Device Files, Transfers, Install APK, Device Shell and pairing SHALL work as on This Computer; pairing SHALL run `adb pair` on that machine and compare versions with its server.

#### Scenario: Cloud PC, phone on a laptop
- **WHEN** the app runs on a Cloud PC, "pixel-7" goes through "laptop" (an SSH Device) and the phone is plugged into the laptop
- **THEN** double clicking "pixel-7" connects "laptop", then finds "Pixel 7 (R58N123ABC) over USB on laptop", and its Logcat can be followed

#### Scenario: No server on the laptop yet
- **WHEN** no adb server runs on "laptop" and its adb is at `~/Android/Sdk/platform-tools/adb`
- **THEN** the steps say "Started adb 1.0.41 on laptop (~/Android/Sdk/platform-tools/adb)"

#### Scenario: Forwarding off
- **WHEN** "lab-box"'s sshd has `AllowTcpForwarding no`
- **THEN** connecting "pixel-7" fails with "lab-box does not allow port forwarding (AllowTcpForwarding in its sshd_config), so its adb server cannot be reached"

### Requirement: A server at an address
An ADB Device whose adb server is at an address SHALL reach it over plain TCP and SHALL NOT start, restart or pair anything there; "Pair with code…" SHALL be greyed with "Pair on the machine that runs the adb server". Its Settings SHALL say under the address: "The adb server there must be started with `adb -a nodaemon server start`. Everything between this computer and it, files and pairing codes included, is not encrypted: prefer an SSH Device on a network you do not trust." When nothing answers there, connecting SHALL fail with "No adb server answers at 10.0.0.9:5037".

#### Scenario: Docker host
- **WHEN** "emu-ci" has adb server at `host.docker.internal:5037` and a server runs there with `-a`
- **THEN** its devices are listed and its Logcat can be followed

### Requirement: Losing the SSH Device of an ADB Device
When the SSH Device an ADB Device goes through loses its connection, the ADB Device SHALL turn to "Connection lost · lab-box is not reachable" and each source following it SHALL draw a Break. When the SSH Device is connected again, by its own reconnect or by the user, the app SHALL find the devices of that server again and the ADB Device and its sources SHALL carry on by themselves as in "Losing and finding an ADB Device again".

#### Scenario: Laptop sleeps
- **WHEN** the Logcat of "pixel-7" through "laptop" is followed and the laptop sleeps for two minutes
- **THEN** the status bar says Reconnecting, a Break "disconnected" is drawn, and when the laptop wakes new lines come after it with no press

### Requirement: Restarting the adb server
"Restart adb server…" SHALL ask "Restart the adb server? Every program using it (Android Studio, scrcpy, other terminals) loses its devices for a few seconds; Logcats in this app go on by themselves." and run nothing until the user agrees. Then it SHALL run `adb kill-server` and `adb start-server` with the program and port the app uses, and find the devices again as after a lost server. It SHALL be offered in Settings › Live & remote › ADB for This Computer, and in the adb server part of an ADB Device that goes through an SSH Device ("Restart adb server on lab-box…"), and never for a server at an address. "Restart with verbose log…" SHALL ask the same and start the server with `ADB_TRACE=all`; the status SHALL then say "verbose log on" until the next restart. "Open adb log" SHALL open the server's log (`log_absolute_path`, or adb's default place) in a Static Log Space, downloading it first from an SSH Device.

#### Scenario: A hung server
- **WHEN** "pixel-7" stays "offline" and the user presses Restart adb server… and agrees
- **THEN** the server is restarted, "pixel-7" is found again, and its Logcat goes on after a Break

#### Scenario: Cancel
- **WHEN** the user presses Restart adb server… and Cancel
- **THEN** nothing is run and Android Studio keeps its devices
