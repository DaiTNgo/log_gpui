## ADDED Requirements

### Requirement: The adb server and the adb program
The app SHALL reach ADB Devices through the adb server at `127.0.0.1:5037` unless `ADB_SERVER_SOCKET` or `ANDROID_ADB_SERVER_PORT` says otherwise, whatever version that server is. When no server answers, the app SHALL start one by running the `adb` program (`adb start-server`) and SHALL say so in the connect steps. The app SHALL NOT stop or restart a server it did not start, SHALL NOT run `adb kill-server`, and SHALL NOT ship an `adb` program of its own.

#### Scenario: Android Studio's server is running
- **WHEN** Android Studio's adb server (1.0.40) runs, the app found `adb` 1.0.41, and the user follows the Logcat of "pixel-7"
- **THEN** the app uses the running server, does not start another one, and Android Studio keeps its devices

#### Scenario: No server yet
- **WHEN** no adb server runs and the user connects "pixel-7"
- **THEN** the steps say "Started adb 1.0.41 (/Users/dnt/Library/Android/sdk/platform-tools/adb)" before "Found Pixel 7 (R58N123ABC) over USB"

### Requirement: Finding the adb program
The app SHALL look for the `adb` program in this order: the ADB program setting; `platform-tools` under `ANDROID_HOME` and `ANDROID_SDK_ROOT`; the Android SDK's usual folder (`~/Library/Android/sdk/platform-tools` on macOS, `%LOCALAPPDATA%\Android\Sdk\platform-tools` on Windows, `~/Android/Sdk/platform-tools` on Linux); `/opt/homebrew/bin` and `/usr/local/bin` on macOS; then `PATH`. The first that answers `adb version` SHALL be used. On Windows it SHALL be started without showing a console window. When the app needs the program and finds none, it SHALL say "adb was not found. Install Android SDK Platform-Tools, or set Settings › Live & remote › ADB program."

#### Scenario: Opened from Finder
- **WHEN** the app is opened from Finder on macOS, whose PATH does not hold the SDK, and `adb` is in `~/Library/Android/sdk/platform-tools`
- **THEN** the app finds and uses it with no setting

#### Scenario: Nothing to find
- **WHEN** no adb server runs and no `adb` program is found, and the user opens the Open picker
- **THEN** the Android devices part shows "adb was not found. Install Android SDK Platform-Tools, or set Settings › Live & remote › ADB program." with a link to that setting

### Requirement: ADB program setting
Settings › Live & remote SHALL have, under a heading "ADB", the setting ADB program: a path, empty by default, with "Choose…". Empty SHALL mean the app finds the program by itself. Under the field the app SHALL say what it uses now: the program's path and version and the running server's version, or that none was found.

#### Scenario: Found by itself
- **WHEN** ADB program is empty and the app found `adb` 1.0.41 in the SDK while a 1.0.41 server runs
- **THEN** under the empty field reads "Found /Users/dnt/Library/Android/sdk/platform-tools/adb · 1.0.41 · server 1.0.41 running"

### Requirement: Android devices in the Open picker
The Open picker SHALL have a part "Android devices", shown when the adb server answers or an ADB Device is saved. It SHALL list, as they come and go and without polling the devices, one row per device the adb server sees, with its model, how it is reached (USB, Wi-Fi, Emulator), its state in words, an App field and "Follow logcat". A saved ADB Device that adb does not see SHALL be listed greyed as "not plugged in". "Follow logcat" SHALL, in order: use the saved ADB Device whose serial is the device's, or else save a new ADB Device named after the model with that serial; connect it, showing its steps on the row; and follow its Logcat, with that Device's buffers and the row's app, into the picker's target Live Log Space (a new one named after the Device by default). A device waiting for USB debugging to be allowed SHALL say "Allow USB debugging on the phone: unlock it and tap Allow" on its row and SHALL go on by itself once allowed. When adb sees no device, the part SHALL say "adb sees no device. Plug one in with USB debugging on, or pair one over Wi-Fi."

#### Scenario: First phone ever
- **WHEN** no ADB Device is saved, the user plugs in a Pixel 7 with USB debugging allowed, opens the Open picker and presses "Follow logcat" on "Pixel 7 · USB · connected"
- **THEN** the ADB Device "pixel-7" (serial R58N123ABC) is saved, and a new Live Log Space "pixel-7" reads `pixel-7:logcat`, with no other step

#### Scenario: Phone not allowed yet
- **WHEN** the user presses "Follow logcat" on a phone that still asks "Allow USB debugging?"
- **THEN** the row says "Allow USB debugging on the phone: unlock it and tap Allow", and when the user taps Allow on the phone the Logcat is followed with no further press

#### Scenario: Known phone
- **WHEN** the ADB Device "pixel-7" with serial R58N123ABC is saved and the user presses "Follow logcat" on that phone's row
- **THEN** no new Device is saved, and "pixel-7" is connected and its Logcat followed

### Requirement: Devices adb sees, in Device Settings
Device Settings of an ADB Device SHALL list, as they come and go, the devices the adb server sees, one row each with the model, the serial, how it is reached and its state in words (connected, waiting for you to allow USB debugging, offline, no permissions, recovery). A click on a row SHALL fill the Device's serial (and clear its Wi-Fi address, since a Device is reached by one of the two), and its name while the name is still the one a new Device gets. The list SHALL come first in the ADB form, under Name; the row the form points at SHALL be marked (a check and the accent), and a line under the list SHALL say what the form connects to ("Serial R58N123ABC", or "Address 192.168.1.20:5555", or that nothing is picked). "Enter by hand" SHALL reveal a two-way switch: USB shows only Serial, Wi-Fi shows only Address and Port, never both; changing the switch clears the side that is hidden. A Device saved with an address opens in Wi-Fi, one saved with a serial in USB. Port SHALL be asked only over Wi-Fi, and a USB Device SHALL NOT be refused for lacking one. When adb is missing or its server cannot be reached, the list SHALL show adb's words with how to fix it (install Platform-Tools or set Settings › Live & remote › ADB program; the Add Device dialog hides Settings, so it is named, not linked) and a "Try again" button.

#### Scenario: Enter a Wi-Fi device by hand
- **WHEN** the user opens "Enter by hand" on a new ADB Device and switches to Wi-Fi
- **THEN** Address and Port (5555) are shown and Serial is not; typing an address and a port of 70000 is refused with "Port is a number from 1 to 65535"; switching to USB clears the address

#### Scenario: Settings of a Device saved over Wi-Fi
- **WHEN** the user opens Settings of an ADB Device saved with address 192.168.50.20 and port 5556
- **THEN** Enter by hand shows Wi-Fi with that address and port, no Serial, and the line under the list says "Address 192.168.50.20:5556"

#### Scenario: adb is not installed
- **WHEN** adb cannot be found and the user opens the ADB form
- **THEN** the list shows "adb was not found…", the fix naming Settings › Live & remote › ADB program, and "Try again"; once adb answers the list fills by itself

#### Scenario: Pick the phone just plugged in
- **WHEN** the user adds a Device, switches "Connect with" to ADB, and plugs in a Pixel 7
- **THEN** a row "Pixel 7 · R58N123ABC · USB · connected" appears without pressing anything, and a click on it sets Serial to `R58N123ABC` and the name to "pixel-7"

### Requirement: Which device a Device is
An ADB Device SHALL be reached, in this order: by the adb transport with its serial; by the Wi-Fi transport adb found by itself for that serial; by its address and port, asking adb to connect to it when needed. When it is reached by address and a serial is saved, the app SHALL check the device's serial and SHALL refuse a device whose serial differs, naming both. A Device with neither serial nor address SHALL connect only when adb sees exactly one device, and SHALL say which one it used.

#### Scenario: Another phone took the address
- **WHEN** "pixel-7" (serial R58N123ABC, address 192.168.1.20:5555) is connected and the device at that address has serial 9A1B2C
- **THEN** connecting fails with "192.168.1.20:5555 is another device (serial 9A1B2C), not pixel-7 (R58N123ABC)" and nothing of that device is read

#### Scenario: Wireless debugging with no address
- **WHEN** "pixel-7" has only its serial, is paired and on the same Wi-Fi with Wireless debugging on, and no cable is plugged
- **THEN** it is reached over Wi-Fi and the status bar says Wi-Fi

### Requirement: Connecting an ADB Device
Connecting an ADB Device SHALL show its steps: the adb server, the device found and how (USB, Wi-Fi, Emulator). For each state adb reports the app SHALL say what to do: unauthorized "Allow USB debugging on the device: unlock it and tap Allow"; offline "The device is offline: unplug it and plug it back, or restart Wireless debugging"; no permissions "This computer may not open the device: add a udev rule for it, or add yourself to the plugdev group"; recovery, sideload, bootloader and rescue by their name; a device not seen "Not plugged in, or USB debugging is off (Settings › Developer options)", adding on Windows "Windows may need the phone maker's USB driver". For unauthorized and offline the app SHALL wait until the device is connected, for as long as the Device is in use, until the user cancels. Once connected the status bar SHALL read "Connected · USB · 4 ms" (or Wi-Fi, or Emulator) with the round trip measured.

#### Scenario: Offline for a moment
- **WHEN** the user connects "pixel-7" while adb reports it offline, and ten seconds later it is connected
- **THEN** the steps say "The device is offline: unplug it and plug it back, or restart Wireless debugging", and then the Device is connected with no press

#### Scenario: Not plugged in
- **WHEN** the user connects "pixel-7" and adb does not see it
- **THEN** connecting fails with "Not plugged in, or USB debugging is off (Settings › Developer options)"

#### Scenario: Not paired over Wi-Fi
- **WHEN** the user connects "tv-box" at 192.168.1.40:37199 and adb answers that it failed to authenticate
- **THEN** connecting fails with adb's words and "Pair it first: Settings › Pair with code…"

### Requirement: The ADB Device tab
Until Device Files are built for ADB, the tab of a connected ADB Device SHALL show a panel of what to read, as for Serial, Telnet and Browser: the Logcat with its buffers to tick, its App field and the last few lines it would read; and a command box with recent commands and the last few lines of the chosen one. The bottom bar SHALL choose the target Live Log Space and have Follow. Connect's steps SHALL show above the panel while connecting. The tab SHALL NOT say ADB is not built yet.

#### Scenario: Double click an ADB Device
- **WHEN** the user double clicks "pixel-7" in the Devices dock
- **THEN** its tab connects it and shows the Logcat with main, system and crash ticked, its App field, a command box and Follow

### Requirement: Pairing over Wi-Fi
Device Settings of an ADB Device SHALL have "Pair with code…", which asks the pairing address and port and the six-digit code the device shows under Wireless debugging › Pair device with pairing code, runs `adb pair`, and shows its result in one sentence. The button SHALL be of normal width. Once `adb pair` succeeds the app SHALL look the device up by mDNS (`adb mdns services`, its `_adb-tls-connect` service on the paired host, tried for a few seconds because the device advertises it a moment later) and fill Address and Port with that connect endpoint, show Enter by hand on Wi-Fi with them, and say so in the result; when mDNS finds nothing the result SHALL say so and ask for the address and port Wireless debugging shows, and fill nothing. The code SHALL NOT be stored. When the `adb` program's version differs from the running server's, the app SHALL first ask "Your adb (41) is not the running adb server (40): pairing restarts the server and drops Android Studio's devices. Pair anyway?" and run nothing until the user agrees. An `adb` program older than 30 SHALL be refused with that reason.

#### Scenario: Pair a TV box
- **WHEN** the user presses "Pair with code…" on "tv-box", types `192.168.1.40:41853` and `482913`
- **THEN** the app shows "Paired with 192.168.1.40" and the code is not in `devices.json` nor in any log

#### Scenario: Paired, and its connect port found
- **WHEN** the user pairs `192.168.1.40:41853` and mDNS lists `_adb-tls-connect` for 192.168.1.40 at port 40123
- **THEN** the result reads "Paired with 192.168.1.40. Address and Port are filled from what adb found: 192.168.1.40:40123", and Address 192.168.1.40, Port 40123 are in the form

#### Scenario: Another adb runs
- **WHEN** a server 1.0.40 runs, the app's `adb` is 1.0.41, and the user presses Pair
- **THEN** the app asks before running `adb pair`

### Requirement: Losing and finding an ADB Device again
When the adb server stops seeing an ADB Device in use, or it stops being connected, the Device SHALL turn to "Connection lost" and each source following it SHALL draw a Break and say Reconnecting. When adb sees it connected again, the Device and its sources SHALL carry on by themselves: over USB for as long as the Device is in use; over Wi-Fi with the same backoff and five-minute limit as SSH, then waiting for Reconnect. The app SHALL learn of a device coming and going from the adb server as it happens and SHALL NOT poll the device. When the adb server itself goes away, the app SHALL connect to it again after a second, starting one only if none answers.

#### Scenario: Unplug and plug back
- **WHEN** the Logcat of "pixel-7" is followed and the user unplugs the cable for 20 s and plugs it back
- **THEN** the status bar says Reconnecting while it is out, a Break "disconnected" is drawn where the lines stopped, and new lines come after it once the phone is back, with no press

#### Scenario: Someone ran adb kill-server
- **WHEN** another terminal runs `adb kill-server` while "pixel-7" is followed
- **THEN** "pixel-7" turns to "Connection lost", and within a few seconds the app has a server again and the Logcat goes on

### Requirement: Terminal and Remote Commands over ADB
In a Live Log Space that follows an ADB Device, the Terminal's `!` and Terminal Commands SHALL run on that Device through `adb shell`, with stdout and stderr apart and the exit status. On a device that cannot give them apart, both SHALL be shown as output with no exit status, and the Terminal SHALL say so once. A Remote Command typed for an ADB Device SHALL be read live as over SSH, exactly as typed: Runs, Exited, Restart and Restart on exit.

#### Scenario: Restart the app from the Terminal
- **WHEN** the user types `!am force-stop com.example.shop` in the Terminal of the Live Log Space "pixel-7"
- **THEN** it runs on the phone, the result line names the lines it caused ("23 new lines in pixel-7"), and the exit status is 0

#### Scenario: A command as a source
- **WHEN** the user types `dumpsys battery` in the command box of "pixel-7"'s tab and presses Follow
- **THEN** its output is read into the Live Log Space "pixel-7" as `pixel-7$ dumpsys battery`, and when it ends the status bar says "Exited (code 0)" with Restart

### Requirement: Android Command Set
When the first ADB Device is saved and no Command Set named "Android" exists, the app SHALL write a Command Set "Android" into the user's own commands, run only on ADB Devices, with `/app-restart` (stop the Device's `package` and open its launcher activity), `/app-stop` (stop it) `/logcat-clear` (`logcat -c`, asked every time) and `/logcat-stats` (`logcat -S`: how many lines and bytes each app, process and tag takes in each buffer, shown in the Device's Terminal). They SHALL be ordinary user commands that can be edited, renamed and deleted; once the Set is deleted the app SHALL NOT make it again. A command that uses `{package}` on a Device without the Device Variable `package` SHALL say "pixel-7 has no package: set the app in its Logcat settings".

#### Scenario: Made once
- **WHEN** the user follows the Logcat of a first phone through the Open picker
- **THEN** the Commands dock lists the Set "Android" with `/app-restart`, `/app-stop`, `/logcat-clear` and `/logcat-stats`

#### Scenario: Find who fills the log
- **WHEN** the user runs `/logcat-stats` on pixel-7
- **THEN** the Device's Terminal shows logcat's statistics, the apps, processes and tags with the most lines first

#### Scenario: Restart the app being read
- **WHEN** "pixel-7" has the default app `com.example.shop` and the user runs `/app-restart` in its Terminal
- **THEN** `am force-stop com.example.shop` and the app's launch run on the phone, and the Logcat of that app goes on across the restart

#### Scenario: Deleted stays deleted
- **WHEN** the user deletes the Set "Android" and later saves another ADB Device
- **THEN** the Set is not made again
