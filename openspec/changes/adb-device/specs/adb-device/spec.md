## ADDED Requirements

### Requirement: The adb server and the adb program
The app SHALL reach ADB Devices through the adb server running on this computer, at `127.0.0.1:5037` unless `ANDROID_ADB_SERVER_PORT` or `ADB_SERVER_SOCKET` says otherwise, whatever version that server is. When no server answers, the app SHALL start one by running the `adb` program (`adb start-server`) and SHALL say so in the connect steps. The app SHALL NOT stop or restart a server it did not start, and SHALL NOT run `adb kill-server`. Before running the `adb` program for anything else while a server of another version runs, the app SHALL ask first and say that the running server and its devices would be restarted.

#### Scenario: Android Studio's server is running
- **WHEN** Android Studio's adb server (1.0.40) runs, the app found `adb` 1.0.41, and the user Connects "pixel-7"
- **THEN** the app uses the running server, does not start another one, and Android Studio keeps its devices

#### Scenario: No server yet
- **WHEN** no adb server runs and the user Connects "pixel-7"
- **THEN** the steps say "Started adb 1.0.41 (/Users/dnt/Library/Android/sdk/platform-tools/adb)" before "Found Pixel 7 (R58N123ABC) over USB"

#### Scenario: Pairing with another adb
- **WHEN** a server 1.0.40 runs, the app's `adb` is 1.0.41, and the user presses "Pair with code…"
- **THEN** the app asks "Your adb (41) is not the running adb server (40): pairing restarts the server and drops Android Studio's devices. Pair anyway?" and runs nothing until the user agrees

### Requirement: Finding the adb program
The app SHALL look for the `adb` program, in this order: the ADB program setting; `platform-tools` under `ANDROID_HOME` and `ANDROID_SDK_ROOT`; the Android SDK's usual folder (`~/Library/Android/sdk/platform-tools` on macOS, `%LOCALAPPDATA%\Android\Sdk\platform-tools` on Windows, `~/Android/Sdk/platform-tools` on Linux); `/opt/homebrew/bin` and `/usr/local/bin` on macOS; then `PATH`. The first one that answers `adb version` SHALL be used. On Windows it SHALL be started without showing a console window. When the app needs the program and finds none, it SHALL say "adb was not found. Install Android SDK Platform-Tools, or set Settings › Live & remote › ADB program."

#### Scenario: Opened from Finder
- **WHEN** the app is opened from Finder on macOS, whose PATH does not hold the SDK, and `adb` is in `~/Library/Android/sdk/platform-tools`
- **THEN** the app finds and uses it with no setting

#### Scenario: Nothing to find
- **WHEN** no adb server runs and no `adb` program is found, and the user Connects "pixel-7"
- **THEN** connecting fails with "adb was not found. Install Android SDK Platform-Tools, or set Settings › Live & remote › ADB program."

### Requirement: ADB program setting
Settings › Live & remote SHALL have, under a heading "ADB", the setting ADB program: a path, empty by default, with "Choose…". Empty SHALL mean the app finds the program by itself. Under the field the app SHALL say what it uses now: the program's path and version and the running server's version, or that none was found.

#### Scenario: Found by itself
- **WHEN** ADB program is empty and the app found `adb` 1.0.41 in the SDK while a 1.0.41 server runs
- **THEN** the field is empty and under it reads "Found /Users/dnt/Library/Android/sdk/platform-tools/adb · 1.0.41 · server 1.0.41 running"

### Requirement: Devices adb sees, in Device Settings
Device Settings of an ADB Device SHALL list, as they come and go, the devices the adb server sees, one row each with the model, the serial, how it is reached (USB, Wi-Fi, emulator) and its state in words (connected, waiting for you to allow USB debugging, offline, no permissions, recovery). A click on a row SHALL fill the Device's serial, and its name while the name is still the one a new Device gets. When adb sees no device, the list SHALL say "adb sees no device. Plug one in with USB debugging on, or pair one over Wi-Fi."

#### Scenario: Pick the phone just plugged in
- **WHEN** the user adds a Device, switches "Connect with" to ADB, and plugs in a Pixel 7
- **THEN** a row "Pixel 7 · R58N123ABC · USB · connected" appears without pressing anything, and a click on it sets Serial to `R58N123ABC` and the name to "pixel-7"

#### Scenario: Not allowed yet
- **WHEN** a Galaxy Tab is plugged in but USB debugging was never allowed for this computer
- **THEN** its row reads "Galaxy Tab · R52T… · USB · waiting for you to allow USB debugging"

### Requirement: Which device a Device is
An ADB Device SHALL be reached, in this order: by the adb transport with its serial; by the Wi-Fi transport adb found by itself for that serial (Wireless debugging of a paired device); by its address and port, asking adb to connect to it when needed. When it is reached by address and a serial is saved, the app SHALL check the device's serial and SHALL refuse a device whose serial differs, naming both. A Device with neither serial nor address SHALL connect only when adb sees exactly one device, and SHALL say which one it used.

#### Scenario: Another phone took the address
- **WHEN** "pixel-7" (serial R58N123ABC, address 192.168.1.20:5555) is Connected and the device at that address has serial 9A1B2C
- **THEN** connecting fails with "192.168.1.20:5555 is another device (serial 9A1B2C), not pixel-7 (R58N123ABC)" and nothing of that device is read

#### Scenario: Wireless debugging with no address
- **WHEN** "pixel-7" has only its serial, the phone is paired and on the same Wi-Fi with Wireless debugging on, and no cable is plugged
- **THEN** Connect reaches it over Wi-Fi and the status bar says Wi-Fi

### Requirement: Connecting an ADB Device
A double click on an ADB Device SHALL Connect it as for SSH: its tab opens with Device Files beside a Device Shell, the steps are printed in the Shell, and connecting reads no log by itself. The steps SHALL name the adb server, the device found and how (USB, Wi-Fi, emulator). For each state adb reports the app SHALL say what to do: unauthorized "Allow USB debugging on the device: unlock it and tap Allow" and wait until it is allowed; offline "The device is offline: unplug it and plug it back, or restart Wireless debugging"; no permissions "This computer may not open the device: add a udev rule for it, or add yourself to the plugdev group"; recovery, sideload, bootloader and rescue by their name; a device not seen "Not plugged in, or USB debugging is off (Settings › Developer options)", adding on Windows "Windows may need the phone maker's USB driver". Once connected the status bar SHALL read "Connected · USB · 4 ms" (or Wi-Fi, or Emulator) with the round trip measured.

#### Scenario: Allow on the phone while connecting
- **WHEN** the user Connects "pixel-7", whose phone shows "Allow USB debugging?"
- **THEN** the Shell shows "Found Pixel 7 (R58N123ABC) over USB" and "Allow USB debugging on the device: unlock it and tap Allow", and as soon as the user taps Allow the Device is connected and Files lists `/sdcard/` with no further action

#### Scenario: Not plugged in
- **WHEN** the user Connects "pixel-7" and adb does not see it
- **THEN** connecting fails with "Not plugged in, or USB debugging is off (Settings › Developer options)" and the Shell offers to press Enter to try again

#### Scenario: Not paired over Wi-Fi
- **WHEN** the user Connects "tv-box" at 192.168.1.40:37199 and adb answers that it failed to authenticate
- **THEN** connecting fails with adb's words and "Pair it first: Settings › Pair with code…"

### Requirement: Pairing over Wi-Fi
Device Settings of an ADB Device SHALL have "Pair with code…", which asks the pairing address and port and the six-digit code that the device shows under Wireless debugging › Pair device with pairing code, runs `adb pair`, and shows its result in one sentence. The code SHALL NOT be stored.

#### Scenario: Pair a TV box
- **WHEN** the user presses "Pair with code…" on "tv-box", types `192.168.1.40:41853` and `482913`
- **THEN** the app shows "Paired with 192.168.1.40" and the code is not in `devices.json` nor in any log

### Requirement: Losing and finding an ADB Device again
When the adb server stops seeing an ADB Device that is connected or followed, or it stops being connected, the Device SHALL turn to "Connection lost", its Shell SHALL end as over SSH, and each source following it SHALL draw a Break and say Reconnecting. When adb sees the device connected again, the Device and its sources SHALL carry on by themselves, with no press: over USB for as long as the Device is in use; over Wi-Fi with the same backoff and five-minute limit as SSH, then waiting for Reconnect. The app SHALL learn of a device coming and going from the adb server as it happens, and SHALL NOT poll the device for it. When the adb server itself goes away, the app SHALL connect to it again after a second, starting one only if none answers.

#### Scenario: Unplug and plug back
- **WHEN** "pixel-7" is followed in the Live Log Space "pixel-7", the user unplugs the cable for 20 s and plugs it back
- **THEN** the status bar says Reconnecting while it is out, the view shows a Break "disconnected" where the lines stopped, and new lines come again after it once the phone is back, with no press

#### Scenario: Someone ran adb kill-server
- **WHEN** another terminal runs `adb kill-server` while "pixel-7" is connected
- **THEN** "pixel-7" turns to "Connection lost", and within a few seconds the app has a server again and "pixel-7" is connected again

### Requirement: Device Files over ADB
Device Files of an ADB Device SHALL start in `/sdcard/` and list each folder's folders and files with size and time, a link to a folder shown and opened as a folder. The first row of every folder SHALL be the Logcat (spec `logcat`). A folder adb may not read SHALL say "pixel-7 does not let adb read /data/" instead of showing an empty list. New folder and Delete SHALL work as over SSH, a folder deleted only when it is empty, with the device's own error shown when it refuses. Names SHALL be passed so that no name is ever run as a command. Following a file SHALL read it live from its last lines up to the Live Window, and after a lost connection SHALL go on from where it stopped when the file is still at least that long, else from its start with a Break. A file followed over ADB SHALL NOT offer Rotated Files, Starting Time, Load more or Open in full; Open a copy and Download SHALL read it whole. A Live Glob SHALL work over ADB as over SSH.

#### Scenario: Open the Device
- **WHEN** "pixel-7" connects
- **THEN** Files shows `/sdcard/` with `logcat` as its first row, then `Android/`, `DCIM/`, `Download/` and the files there with sizes and times

#### Scenario: A folder adb cannot read
- **WHEN** the user types `/data/` in Files of "pixel-7"
- **THEN** Files says "pixel-7 does not let adb read /data/" and the list is not shown empty

#### Scenario: A name with a quote
- **WHEN** the user deletes `/sdcard/Download/it's; rm -rf x.txt` on "pixel-7"
- **THEN** only that file is deleted

#### Scenario: Follow an app's own log file
- **WHEN** the user ticks `/sdcard/Android/data/com.example.shop/files/app.log` and presses Follow
- **THEN** the Live Log Space "pixel-7" follows it as `pixel-7:/sdcard/Android/data/com.example.shop/files/app.log`, and its menu has no Load more, Starting Time or Open in full

### Requirement: Transfers over ADB
Upload and Download over ADB SHALL be `adb push` and `adb pull` done through the adb server, each a Transfer in the Transfers panel with direction, name, progress and speed, cancellable while it runs, as over SSH. Download SHALL write the whole file or nothing, as over SSH.

#### Scenario: Push a config file
- **WHEN** the user drops `config.json` on Files of "pixel-7" at `/sdcard/Download/`
- **THEN** a Transfer up to `pixel-7:/sdcard/Download/` shows its progress, and the file is listed there when it is done

### Requirement: Installing an APK
Device Files of an ADB Device, and of no other Connection Type, SHALL have an "Install APK…" icon on its toolbar that picks one or more `.apk` files on this computer. Each SHALL be a Transfer "Install <name>" with its progress, ending "Installed" or the reason the device gave. An app already installed SHALL be replaced, keeping its data. Dropping an `.apk` on Files SHALL upload it like any file and SHALL NOT install it.

#### Scenario: Install a build
- **WHEN** the user picks `shop-debug.apk` with "Install APK…" on "pixel-7"
- **THEN** the Transfer "Install shop-debug.apk" shows its progress and ends "Installed"

#### Scenario: The device refuses
- **WHEN** the APK is an older version of an app installed on "pixel-7"
- **THEN** the Transfer ends with "INSTALL_FAILED_VERSION_DOWNGRADE" in red

### Requirement: Device Shell over ADB
The Device Shell of an ADB Device SHALL be the device's own interactive shell, as `adb shell` gives it, in a terminal on the device whose size follows the Shell's pane. Over ADB, Device Files SHALL NOT follow the Shell's folder. Devices too old to change the terminal's size SHALL still get a shell, of a fixed size.

#### Scenario: Resize the pane
- **WHEN** the user hides the dock of "pixel-7"'s tab while `top` runs in its Shell
- **THEN** `top` redraws to the wider pane

### Requirement: Terminal and Remote Commands over ADB
In a Live Log Space that follows an ADB Device, the Terminal's `!` and Terminal Commands SHALL run on that Device through `adb shell`, with stdout and stderr apart and the exit status, as over SSH. On a device that cannot give them apart, both SHALL be shown as output, with no exit status, and the Terminal SHALL say so once. A Remote Command typed for an ADB Device (`pixel-7$ dumpsys battery`) SHALL be read live as over SSH: Runs, Exited, Restart and Restart on exit.

#### Scenario: Restart the app from the Terminal
- **WHEN** the user types `!am force-stop com.example.shop && am start -n com.example.shop/.Main` in the Terminal of "pixel-7"
- **THEN** it runs on the phone, the result line names the lines it caused in the Logcat ("23 new lines in pixel-7"), and the exit status is 0

#### Scenario: A command as a source
- **WHEN** the user types `pixel-7$ dumpsys battery` in the picker and presses Follow
- **THEN** its output is read into the Live Log Space "pixel-7" as `pixel-7$ dumpsys battery`, and when it ends the status bar says "Exited (code 0)" with Restart
