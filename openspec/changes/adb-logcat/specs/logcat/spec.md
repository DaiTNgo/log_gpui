## ADDED Requirements

### Requirement: Following a Logcat
A Logcat SHALL be followed from the Android devices part of the Open picker, from the ADB Device tab, or from the Open picker's list of a saved ADB Device as `pixel-7:logcat`, into a Live Log Space chosen as files are. Its name SHALL be `<device>:logcat`, with ` · <package>` when it reads one app, and its tooltip SHALL show the command run. A Logcat SHALL sit in a Live Log Space next to sources of other Devices and of this computer, on one timeline.

#### Scenario: Logcat beside a server log
- **WHEN** the Live Log Space "checkout" follows `/srv/api/app.log` on "prod-2" and the user adds `pixel-7:logcat · com.example.shop` to it
- **THEN** both are read on one timeline, and Sources lists both with their Devices and Clock Offsets

### Requirement: Logcat buffers and one app
A Logcat SHALL read the buffers ticked for it among main, system, crash, events and radio (at least one ticked) and, when an app is set, only that app's lines, including after the app is stopped and started again. The app SHALL be chosen where the Logcat is followed or edited, in an App field that suggests the packages installed on the device, third-party ones first; empty SHALL mean every app. Device Settings › Logcat SHALL keep the default buffers and the default app a new Logcat of that Device starts with; the default app SHALL be the Device Variable `package`. A package that is not installed SHALL fail the Logcat with "com.example.shop is not installed on pixel-7". A Logcat already followed SHALL keep what it was followed with until it is edited; Edit… in Sources SHALL change its buffers and app in place, drawing a Break that says what it reads now and starting a new Generation.

#### Scenario: Pick the app on the row
- **WHEN** the user types `shop` in the App field of the Pixel 7 row in the Open picker, picks `com.example.shop` and presses "Follow logcat"
- **THEN** only lines of that app are read, and the source is named `pixel-7:logcat · com.example.shop`

#### Scenario: The app crashes and starts again
- **WHEN** the Logcat of `com.example.shop` is followed and the app crashes and is opened again with a new process id
- **THEN** the crash lines and the lines of the new process both come, with no press

#### Scenario: Switch to every app
- **WHEN** the user chooses Edit… on `pixel-7:logcat · com.example.shop` in Sources and empties the App field
- **THEN** the lines so far stay, a Break reads "now reads main, system, crash · every app", and lines of every app come after it

### Requirement: Logcat lines as columns
A Logcat SHALL be read with the built-in Log Format "logcat" unless the user chooses another for it, whatever its name. Each line SHALL keep its own time with its year, its level (V, D, I, W, E, F), its tag in MODULE, its process id and thread id as the columns `pid` and `tid`, and its message, all as written in the line. A line logcat prints that is not a log line (`--------- beginning of crash`) SHALL be kept as written. Auto-detect SHALL also read logcat lines that carry a year, so a saved `adb logcat -v year` file opens with these columns.

#### Scenario: A crash line
- **WHEN** the phone logs `2026-12-17 10:07:10.123 +0700  4321  4398 E AndroidRuntime: FATAL EXCEPTION: main`
- **THEN** its row shows TIMESTAMP `2026-12-17 10:07:10.123 +0700`, LEVEL `E` counted as an error, MODULE `AndroidRuntime`, pid `4321`, tid `4398` and MESSAGE `FATAL EXCEPTION: main`

#### Scenario: Hide a noisy tag
- **WHEN** the user right clicks MODULE `chatty` on a row of the Live Log Space "pixel-7" and hides it
- **THEN** lines with that tag leave the view and the Logcat goes on being read

### Requirement: Logcat on the device's clock
The time of a Logcat line SHALL be the device's time as written. The Logcat's Device SHALL have a Clock Offset in the Live Log Space like any Device, 0 by default and changed only by the user. When the device's clock differs from this computer's by more than one second, Sources SHALL say by how much and which is behind, next to that Device's offset, and the app SHALL NOT change the offset from it. On a device whose logcat cannot write the year (Android 6 and older), times SHALL be read as a logcat file without a year is, and Sources SHALL say "Logcat times have no year on this device".

#### Scenario: The phone's clock is late
- **WHEN** "pixel-7"'s clock is 3 minutes 12 seconds behind this computer and its Logcat is followed
- **THEN** lines show the phone's own times, the offset of "pixel-7" stays 0, and Sources says "pixel-7's clock is 3 min 12 s behind this computer"

### Requirement: First read and going on after a lost connection
A Logcat SHALL first read what the device's buffers hold, up to the Live Window, then new lines as they are logged. When the connection to the device is lost and found again, or logcat ends on the device, the Logcat SHALL go on from the time of its last line by itself, drawing a Break that says from when it resumed, and SHALL NOT show again a line it already has. When the device cannot be asked for lines since a time, the Logcat SHALL be run again from its buffers with a Break that says lines may be missing or repeated.

#### Scenario: Plug in after a crash
- **WHEN** the app crashed on the phone a minute ago and the user then plugs it in and follows its Logcat
- **THEN** the crash lines are in the view, followed by new lines as they come

#### Scenario: Unplugged for a minute
- **WHEN** the Logcat of "pixel-7" is followed, the cable is out from 10:42:07 to 10:43:10, and the phone keeps logging meanwhile
- **THEN** after it is back, a Break "reconnected, resumed from 10:42:07" is drawn, the lines logged while it was out come after it, and no line before 10:42:07 is shown twice

### Requirement: Pause and the Live Window for Logcat
Pause SHALL stop the view taking in Logcat lines while logcat goes on being read on the device's side, holding at most the Live Window of lines; when more came meanwhile, the oldest SHALL be dropped with a Break, as for a Remote Command.

#### Scenario: Paused during a burst
- **WHEN** the Live Log Space "pixel-7" is paused, the Live Window is 100,000 lines, and the phone logs 150,000 lines meanwhile
- **THEN** on Resume the newest 100,000 come at once after a Break saying older lines left the window, and logcat on the phone was never stopped
