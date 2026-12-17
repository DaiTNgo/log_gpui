## ADDED Requirements

### Requirement: Device Files over ADB
When ADB Device Files are built, the tab of a connected ADB Device SHALL show Device Files beside a Device Shell, as for SSH, instead of the panel of what to read. Device Files of an ADB Device SHALL start in `/sdcard/` and list each folder's folders and files with size and time, a link to a folder shown and opened as a folder. The first row of every folder SHALL be the Logcat (spec `logcat`). A folder adb may not read SHALL say "pixel-7 does not let adb read /data/" instead of showing an empty list. New folder and Delete SHALL work as over SSH, a folder deleted only when it is empty, with the device's own error shown when it refuses. Names SHALL be passed so that no name is ever run as a command. Following a file SHALL read it live from its last lines up to the Live Window, and after a lost connection SHALL go on from where it stopped when the file is still at least that long, else from its start with a Break. A file followed over ADB SHALL NOT offer Rotated Files, Starting Time, Load more or Open in full; Open a copy and Download SHALL read it whole. A Live Glob SHALL work over ADB as over SSH.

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
Device Files of an ADB Device, and of no other Connection Type, SHALL have an "Install APK…" icon on its toolbar that picks one or more `.apk` files on this computer. Each SHALL be a Transfer "Install <name>" with its progress, ending "Installed" or the reason the device gave. An app already installed SHALL be replaced, keeping its data. Dropping an `.apk` on Files SHALL upload it like any file and SHALL NOT install it. When the reason the device gives is one a setting of the phone or its maker causes, the Transfer SHALL add a short hint after it; the app SHALL NOT guess a hint from the model alone.

#### Scenario: Install a build
- **WHEN** the user picks `shop-debug.apk` with "Install APK…" on "pixel-7"
- **THEN** the Transfer "Install shop-debug.apk" shows its progress and ends "Installed"

#### Scenario: The device refuses
- **WHEN** the APK is an older version of an app installed on "pixel-7"
- **THEN** the Transfer ends with "INSTALL_FAILED_VERSION_DOWNGRADE" in red

#### Scenario: Install via USB is off
- **WHEN** a Xiaomi phone refuses the install with `INSTALL_FAILED_USER_RESTRICTED`
- **THEN** the Transfer ends with that reason and "On Xiaomi, turn on Developer options › Install via USB"

### Requirement: Device Shell over ADB
The Device Shell of an ADB Device SHALL be the device's own interactive shell, as `adb shell` gives it, in a terminal on the device whose size follows the Shell's pane. Over ADB, Device Files SHALL NOT follow the Shell's folder. Devices too old to change the terminal's size SHALL still get a shell, of a fixed size.

#### Scenario: Resize the pane
- **WHEN** the user hides the dock of "pixel-7"'s tab while `top` runs in its Shell
- **THEN** `top` redraws to the wider pane

