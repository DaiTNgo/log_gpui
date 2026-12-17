## ADDED Requirements

### Requirement: Advanced options of a Logcat
A Logcat SHALL have an "Advanced…" part, folded by default, in Edit… in Sources, on the Android device row of the Open picker and in Device Settings › Logcat (where it sets what a new Logcat of that Device starts with). It SHALL hold:
- **Filter on device:** logcat filter specs (`Tag:Level` words such as `MyTag:V *:S`), a process id (`--pid`) and a regex (`-e`);
- **Time:** ms (default), µs (`-v usec`), ns (`-v nsec`), and "since boot" (`-v monotonic`) instead of the date and time;
- **Line layout:** threadtime (default), time, brief, process, tag, thread, raw or long;
- **Extra arguments:** free text added at the end of the command.

A Logcat whose Advanced part is all at its defaults SHALL run exactly as one without it. A Logcat with any Advanced option set SHALL show "advanced" after its name in Sources, with the options in the tooltip. Saving Edit… with changed Advanced options SHALL change the Logcat in place, with a Break saying what it reads now, as Edit… does for buffers and apps.

#### Scenario: A user who never opens Advanced
- **WHEN** a user follows a Logcat without opening Advanced…
- **THEN** it runs with `-v threadtime -v year -v zone` and every Logcat feature works, as before this change

#### Scenario: Filter on the device
- **WHEN** the user writes `OkHttp:D *:S` in Filter on device and saves Edit…
- **THEN** a Break reads "now reads main, system, crash · filtered on the device: OkHttp:D *:S" and only OkHttp lines of level D and above come

### Requirement: The command built from the options
The app SHALL build the logcat command from the Logcat's buffers, apps and Advanced options, and from nothing else. The line layout SHALL replace `threadtime`; `-v year -v zone` SHALL be added to every layout that carries a date; the time option SHALL add its `-v` word; `-v uid` SHALL be added when the app's AppSet needs it and the layout has a pid. Extra arguments SHALL go last, split as a shell would split them, and SHALL NOT be passed to a shell on the device. The command SHALL be shown, read-only, under the Advanced part ("Runs: logcat -v time -v year -v zone -b main,system,crash -T 500 OkHttp:D *:S").

#### Scenario: The command shown
- **WHEN** the user picks layout `time` and time µs in Advanced…
- **THEN** the part shows "Runs: logcat -v time -v year -v zone -v usec -b main,system,crash -T 500" before Save

### Requirement: Options refused with their reason
Advanced SHALL refuse, in Extra arguments and in Filter on device, an option that cannot serve a followed read, naming it and the reason, and SHALL keep Save off while one is there:
- `-f`, `-r`, `-n`, `--id`: "writes to a file on the device: nothing would come here";
- `-c`, `-g`, `-G`, `-S`, `-p`, `-P`: "changes or reports on the buffers and ends: use /logcat-clear or /logcat-stats";
- `-L`, `-d`, `-t`: "reads once and ends: use Open last boot's log, or a Logcat reads the newest lines itself";
- `-v color`: "adds colour codes to the text";
- `-B`, `--binary`: "binary lines cannot be read as text";
- `-b`, `-T`, `--uid`, `-v` with a layout or time word: "set by the fields above".

#### Scenario: A file option
- **WHEN** the user writes `-f /sdcard/log.txt` in Extra arguments
- **THEN** the field says "-f writes to a file on the device: nothing would come here" and Save stays off

### Requirement: Features greyed when the lines lack what they need
From the Logcat's options the app SHALL know what its lines carry, and SHALL grey, never hide, each feature that needs what is missing, with the reason in its tooltip:
- **no pid** (layouts tag, raw): the App field and the process names ("the app filter needs a pid on each line: layout tag has none"); a Logcat with apps set SHALL NOT be saved with such a layout;
- **no tag** (layouts process, thread, raw): the Line Menu's "Hide tag" and "Show tag" on its rows;
- **no tid** (layouts time, brief, process, tag, raw): nothing is greyed; the Logcat has no tid column;
- **no date** (layouts brief, tag, process, thread, raw, and time "since boot"): resuming by time after a lost connection ("on reconnect this Logcat reads from then on: lines in between may be missing").

A greyed feature SHALL come back as soon as Edit… gives the lines what it needs.

#### Scenario: Layout tag with an app
- **WHEN** the user picks layout `tag` in Advanced… of `pixel-7:logcat · com.example.shop`
- **THEN** the App field is greyed with "the app filter needs a pid on each line: layout tag has none" and Save stays off until the apps are emptied or the layout changed

#### Scenario: Hide tag on a process layout
- **WHEN** the user right-clicks a row of a Logcat read with layout `process`
- **THEN** the Line Menu shows "Hide tag" greyed, its tooltip "this Logcat's lines have no tag column (layout process)"

### Requirement: Arrival Time for a Logcat without dates
The lines of a Logcat whose layout or time option gives no date SHALL be given Arrival Time: the time the app read each line, the lines of the first read given the time it started. The line's text SHALL stay as logcat wrote it. Its TIMESTAMP cell SHALL show the Arrival Time in muted italics, and Sources SHALL say "no dates on these lines: ordered by the time they arrived". Time Range, Go to Time, Time Delta and the merged timeline SHALL work on it. A line read with "since boot" SHALL keep its seconds since boot in a `uptime` column.

#### Scenario: Brief beside a server log
- **WHEN** a Logcat read with layout `brief` is followed in a Live Log Space beside an SSH server log
- **THEN** its lines take their place on the timeline by the time they arrived, their times in muted italics

### Requirement: Lines left out on the device
A Logcat with a filter on the device SHALL say so in Sources, apart from the app's own Filter: "filtered on the device: lines left out there cannot be shown". Clearing the app's Filter SHALL NOT bring those lines back; emptying Filter on device in Edit… SHALL, from then on.

#### Scenario: Clear the Filter
- **WHEN** a Logcat filtered on the device with `*:W` is shown and the user clears the Filter section
- **THEN** no line below W appears, and Sources still reads "filtered on the device: lines left out there cannot be shown"
