## ADDED Requirements

### Requirement: Following a Logcat
A Logcat SHALL be followed from the Android devices part of the Open picker, from the ADB Device tab, or from the Open picker's list of a saved ADB Device as `pixel-7:logcat`, into a Live Log Space chosen as files are. Its name SHALL be `<device>:logcat`, with the apps it reads after it as requirement "Logcat buffers and apps" says, and its tooltip SHALL show the command run. A Logcat SHALL sit in a Live Log Space next to sources of other Devices and of this computer, on one timeline.

#### Scenario: Logcat beside a server log
- **WHEN** the Live Log Space "checkout" follows `/srv/api/app.log` on "prod-2" and the user adds `pixel-7:logcat · com.example.shop` to it
- **THEN** both are read on one timeline, and Sources lists both with their Devices and Clock Offsets

### Requirement: Logcat buffers and apps
A Logcat SHALL read the buffers ticked for it among main, system, crash, events, radio and kernel (at least one ticked) and, when apps are set, only the lines of those apps, found as requirement "The app finds an app's processes by itself" says. The apps SHALL be chosen where the Logcat is followed or edited, in an App field that takes one or more packages and suggests the packages installed on the device, third-party ones first; empty SHALL mean every app. Its name SHALL end with ` · <package>` for one app and ` · <first package> +<n>` for more, the tooltip listing them all. Device Settings › Logcat SHALL keep the default buffers and the default app a new Logcat of that Device starts with; the default app SHALL be the Device Variable `package`. A package that is not installed SHALL fail the Logcat with "com.example.shop is not installed on pixel-7". A Logcat already followed SHALL keep what it was followed with until it is edited; Edit… in Sources SHALL change its buffers and apps in place, drawing a Break that says what it reads now and starting a new Generation.

#### Scenario: Pick the app on the row
- **WHEN** the user types `shop` in the App field of the Pixel 7 row in the Open picker, picks `com.example.shop` and presses "Follow logcat"
- **THEN** only lines of that app are read, and the source is named `pixel-7:logcat · com.example.shop`

#### Scenario: Two apps
- **WHEN** the user picks `com.example.shop` and `com.example.pay` in the App field and follows the Logcat
- **THEN** lines of both apps are read in one source named `pixel-7:logcat · com.example.shop +1`

#### Scenario: The app crashes and starts again
- **WHEN** the Logcat of `com.example.shop` is followed and the app crashes and is opened again with a new process id
- **THEN** the crash lines and the lines of the new process both come, with no press

#### Scenario: Switch to every app
- **WHEN** the user chooses Edit… on `pixel-7:logcat · com.example.shop` in Sources and empties the App field
- **THEN** the lines so far stay, a Break reads "now reads main, system, crash · every app", and lines of every app come after it

### Requirement: The kernel buffer
The kernel buffer SHALL be offered with the other buffers, unticked by default. Its lines SHALL be kept whatever apps the Logcat is set to, since they belong to no app. When the device keeps no kernel log (most phones sold to the public keep it only on test builds), the Logcat SHALL read its other buffers and Sources SHALL say "pixel-7 keeps no kernel log: phones usually keep it only on test builds and emulators"; a Logcat with the kernel buffer alone ticked SHALL show that note and read nothing.

#### Scenario: Kernel lines beside one app
- **WHEN** the user ticks kernel for `pixel-7:logcat · com.example.shop` in Edit… and saves
- **THEN** the kernel's lines come beside the lines of `com.example.shop`, on one timeline, and lines of other apps still do not

#### Scenario: A phone without a kernel log
- **WHEN** the user ticks kernel on a phone that keeps no kernel log
- **THEN** the main, system and crash lines still come and Sources says "pixel-7 keeps no kernel log: phones usually keep it only on test builds and emulators"

### Requirement: The log of the last boot
A followed Logcat SHALL offer "Open last boot's log" in its menu in Sources and on the ADB Device tab. It SHALL add to the same Live Log Space a source named `<device>:logcat (last boot)`, with the apps after it as a Logcat's name has them, that reads once what the device kept from before its last restart (`logcat -L`), with the same buffers and apps as the Logcat it came from, on the device's clock, and then ends: it SHALL NOT be followed, resumed or read again on reconnect, and it SHALL say "last boot's log read" when done. When the device kept none, it SHALL end with "pixel-7 kept no log of its last boot" and add no lines.

#### Scenario: After the phone restarted by itself
- **WHEN** the phone restarted during a test and the user chooses "Open last boot's log" on `pixel-7:logcat · com.example.shop`
- **THEN** `pixel-7:logcat (last boot) · com.example.shop` shows the shop app's lines from before the restart, and the followed Logcat goes on beside it

#### Scenario: Nothing kept
- **WHEN** the user chooses "Open last boot's log" on a phone that keeps no log across restarts
- **THEN** the source ends with "pixel-7 kept no log of its last boot" and no line is added

### Requirement: The app finds an app's processes by itself
The user SHALL only name the app. The app SHALL work out by itself which processes belong to it and keep every line they log, with no further choice or press, while the Logcat is read:
- every process running under one of the package's uids, in every user of the device (a work profile included);
- every process whose name is the package or starts with `<package>:`, whatever its uid (isolated services, an app zygote's children), found at start from the device's process list;
- a process of the app that starts while the Logcat is read, from the moment the system logs its start, so its first lines are kept;
- the lines the system (uid 1000) logs about the app: lines that name one of its packages, or a process id of one of its processes (its start, its death, an ANR).

Lines of other processes SHALL be dropped as they come and SHALL NOT be kept. A process of another app that the app uses (a WebView renderer, Google Play services) SHALL NOT be counted as the app's. On a device whose logcat cannot write the uid of a line (Android 6 and older), the app SHALL keep the lines of the processes it found from the device's process list, asked again every 2 s, and Sources SHALL say "On this Android version the first lines of a new process of the app may be missed".

#### Scenario: Several processes of one app
- **WHEN** `com.example.maps` runs as `com.example.maps` (pid 4127), `com.example.maps:remote` (pid 4190) and `com.example.maps:sync` (pid 4201), and its Logcat is followed
- **THEN** the lines of all three come in one source, and no other app's lines come

#### Scenario: A new process starts
- **WHEN** the Logcat of `com.example.maps` is read and the app starts its `:sync` process, which logs its first line at once
- **THEN** that first line is in the view, with no press

#### Scenario: An isolated service
- **WHEN** `com.example.maps` starts an isolated service `com.example.maps:render` that runs under its own uid
- **THEN** its lines come in the Logcat

#### Scenario: An ANR
- **WHEN** `com.example.maps` stops answering and the system logs `ANR in com.example.maps` and the lines after it
- **THEN** those system lines are in the Logcat of `com.example.maps`, and other system lines are not

#### Scenario: The app dies
- **WHEN** the system logs `Process com.example.maps:remote (pid 4190) has died`
- **THEN** that line is in the Logcat, and Sources no longer lists pid 4190

### Requirement: The app's processes named
Sources SHALL list, under a Logcat of one or more apps, the processes found and still running, each as its name after the package (`main` for the process named as the package) and its pid, updated as they start and die. Hovering a `pid` cell of a Logcat line SHALL show the name of that process, and the Inspector SHALL show it next to the line's pid. The name SHALL NOT be written into the line or any cell (ADR-0007).

#### Scenario: Sources
- **WHEN** the Logcat of `com.example.maps` has found the three processes of the scenario above
- **THEN** Sources shows "3 processes: main 4127 · :remote 4190 · :sync 4201" under it

#### Scenario: Hover a pid
- **WHEN** the user hovers the `pid` cell `4190` of a Logcat line
- **THEN** a tooltip says `com.example.maps:remote`, and the cell still shows `4190`

### Requirement: Logcat lines as columns
A Logcat SHALL be read with the built-in Log Format "logcat" unless the user chooses another for it, whatever its name. Each line SHALL keep its own time with its year, its level (V, D, I, W, E, F), its tag in MODULE, its process id and thread id as the columns `pid` and `tid`, and its message, all as written in the line. The uid logcat writes in front of each line for the app to sort lines by SHALL be taken off before the line is kept, so the stored line is the one `-v threadtime` gives. A line logcat prints that is not a log line (`--------- beginning of crash`) SHALL be kept as written. Auto-detect SHALL also read logcat lines that carry a year, so a saved `adb logcat -v year` file opens with these columns.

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
