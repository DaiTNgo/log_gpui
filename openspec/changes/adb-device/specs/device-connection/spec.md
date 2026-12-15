## MODIFIED Requirements

### Requirement: Device ADB
An ADB Device SHALL connect over USB or Wi-Fi through the adb server of this computer (spec `adb-device`). Its Settings SHALL have, under "Device": the name, the serial, the address and port for Wi-Fi (port 5555 by default, with a note that Wireless debugging picks a new port each time it is turned on), the list of devices adb sees with their state (a click fills the serial), and "Pair with code…" for Wireless debugging (Android 11 and later). A device waiting for USB debugging to be allowed SHALL be shown with a reminder to unlock it and allow it. Its Settings SHALL also have a Logcat section: the buffers main, system, crash, events and radio to tick (main, system and crash by default) and an optional app by package name (spec `logcat`). Each Logcat line SHALL keep its own time, level, tag, process id and thread id. Device Files, the Device Shell, Transfers and APK install SHALL work over ADB; the Device tab SHALL NOT say ADB is not built yet.

#### Scenario: Device not allowed yet
- **WHEN** a Galaxy Tab is plugged in over USB but USB debugging was never allowed for this computer
- **THEN** the list of devices in Settings shows it as waiting for you to allow USB debugging, and Connect says "Allow USB debugging on the device: unlock it and tap Allow" and waits

#### Scenario: Only one app
- **WHEN** the user types the package `com.example.shop` in Settings of "pixel-7", then ticks `logcat` in Files and presses Follow
- **THEN** only Logcat lines of that app's process are followed

#### Scenario: ADB is built
- **WHEN** the user double clicks the ADB Device "pixel-7" in the Devices dock
- **THEN** its tab connects it and shows Device Files beside the Device Shell, not "Reading logcat and files over ADB is not built yet"
