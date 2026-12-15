## ADDED Requirements

### Requirement: Logcat in Device Files
Device Files of a connected ADB Device SHALL show the Logcat as the first row of every folder, before the folders and files of the device, named `logcat` with what it reads ("main, system, crash", and the app when one is set). Ticking it and pressing Follow SHALL add a Logcat to the Live Log Space chosen, as files are added. Open a copy SHALL NOT be offered for it. Its ⋯ menu SHALL have Follow in a Log Space and "Logcat settings…", which opens Device Settings at Logcat. The Open picker SHALL offer it too, as `pixel-7:logcat`.

#### Scenario: Follow Logcat
- **WHEN** "pixel-7" is connected, the user ticks `logcat` in Files, keeps "New Live Log Space “pixel-7”" and presses Follow
- **THEN** the Live Log Space "pixel-7" is made and reads the Logcat of the phone, shown in its sidebar as `pixel-7:logcat`

#### Scenario: Logcat beside a file
- **WHEN** the user ticks `logcat` and `/sdcard/Android/data/com.example.shop/files/app.log` and presses Follow
- **THEN** one Live Log Space reads both on one timeline

### Requirement: Logcat buffers and one app
Device Settings of an ADB Device SHALL have a Logcat section with the buffers main, system, crash, events and radio to tick (main, system and crash by default; at least one always ticked) and an optional app, by its package name. A Logcat SHALL read only the buffers ticked and, when an app is set, only that app's lines, including after the app is stopped and started again. A package that is not installed SHALL fail the Logcat with "com.example.shop is not installed on pixel-7". A Logcat already followed SHALL keep what it was followed with until it is edited; Edit… on it SHALL change its buffers and app in place, drawing a Break that says what it reads now and starting a new Generation.

#### Scenario: Only one app
- **WHEN** the user sets the app `com.example.shop` in Settings of "pixel-7", then follows `logcat`
- **THEN** only lines of that app's process are read, and its name is `pixel-7:logcat · com.example.shop`

#### Scenario: The app crashes and starts again
- **WHEN** the Logcat of `com.example.shop` is followed and the app crashes and is opened again with a new process id
- **THEN** the crash lines and the lines of the new process both come, with no press

#### Scenario: Add the events buffer
- **WHEN** the user chooses Edit… on `pixel-7:logcat`, ticks events and saves
- **THEN** the lines so far stay, a Break reads "now reads main, system, crash, events", and events lines come after it

### Requirement: Logcat lines as columns
A Logcat SHALL be read with the built-in Log Format "logcat" unless the user chooses another for it, whatever its name. Each line SHALL keep its own time with its year, its level (V, D, I, W, E, F), its tag in MODULE, its process id and thread id as the columns `pid` and `tid`, and its message, all as written in the line. A line logcat prints that is not a log line (`--------- beginning of crash`) SHALL be kept as written. Auto-detect SHALL also read logcat lines that carry a year, so a saved `adb logcat -v year` file opens with these columns.

#### Scenario: A crash line
- **WHEN** the phone logs `2026-12-15 10:07:10.123 +0700  4321  4398 E AndroidRuntime: FATAL EXCEPTION: main`
- **THEN** its row shows TIMESTAMP `2026-12-15 10:07:10.123 +0700`, LEVEL `E` counted as an error, MODULE `AndroidRuntime`, pid `4321`, tid `4398` and MESSAGE `FATAL EXCEPTION: main`

#### Scenario: Filter by tag
- **WHEN** the user filters MODULE to `ActivityManager` in the Live Log Space "pixel-7"
- **THEN** the Bottom View lists only lines logged with that tag

### Requirement: Logcat on the device's clock
The time of a Logcat line SHALL be the device's time as written, never moved to this computer's clock. When the device's clock differs from this computer's by more than 5 seconds, Connection Details SHALL say by how much and which is behind. On a device whose logcat cannot write the year (Android 6 and older), times SHALL be read as a logcat file without a year is today, and Connection Details SHALL say "Logcat times have no year on this device".

#### Scenario: The phone's clock is late
- **WHEN** "pixel-7"'s clock is 3 minutes 12 seconds behind this computer and its Logcat is followed
- **THEN** lines show the phone's own times, and Connection Details says "pixel-7's clock is 3 min 12 s behind this computer"

### Requirement: First read and going on after a lost connection
A Logcat SHALL first read what the device's buffers hold, up to the Live Window, then new lines as they are logged. When the connection to the device is lost and found again, or logcat ends on the device, the Logcat SHALL go on from the time of its last line by itself, drawing a Break that says from when it resumed, and SHALL NOT show again a line it already has. When the device cannot be asked for lines since a time, the Logcat SHALL be run again from its buffers with a Break that says lines may be missing or repeated.

#### Scenario: Plug in after a crash
- **WHEN** the app crashed on the phone a minute ago and the user then plugs it in and follows `logcat`
- **THEN** the crash lines are in the view, followed by new lines as they come

#### Scenario: Unplugged for a minute
- **WHEN** the Logcat of "pixel-7" is followed, the cable is out from 10:42:07 to 10:43:10, and the phone keeps logging meanwhile
- **THEN** after it is back, a Break "reconnected, resumed from 10:42:07" is drawn, the lines logged while it was out come after it, and no line before 10:42:07 is shown twice

### Requirement: Pause and the Live Window for Logcat
Pause SHALL stop the view taking in Logcat lines while the Logcat goes on being read on the device's side, holding at most the Live Window of lines; when more came meanwhile, the oldest SHALL be dropped with a Break, as for a Remote Command. The Live Window SHALL apply to a Logcat as to a Remote Command.

#### Scenario: Paused during a burst
- **WHEN** the Live Log Space "pixel-7" is paused, the Live Window is 100,000 lines, and the phone logs 150,000 lines meanwhile
- **THEN** on Resume the newest 100,000 come at once after a Break saying older lines left the window, and logcat on the phone was never stopped
