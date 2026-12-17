## ADDED Requirements

### Requirement: Built-in Log Formats for every logcat layout
The app SHALL ship built-in Log Formats, listed with the other built-in formats, that read logcat lines in each layout into columns:

| Layout | Columns |
|---|---|
| threadtime | timestamp, pid, tid, level, module, message |
| time | timestamp, level, module, pid, message |
| brief | level, module, pid, message |
| process | level, pid, message (the tag in brackets at the end stays in the message) |
| tag | level, module, message |
| thread | level, pid, tid, message |
| long | timestamp, pid, tid, level, module, message (the record's lines joined) |
| Android Studio copy | timestamp, pid, tid, module, package, level, message |

Each format SHALL read the date with or without the year, with or without the zone, with ms, µs or ns, as `epoch` seconds and as `monotonic` seconds since boot (then in an `uptime` column, the line given no timestamp), and a uid before the pid when `-v uid` wrote one. `raw` SHALL have no format: its lines are messages only. A `-v long` record SHALL be one row: its header line `[ date pid: tid level/tag ]`, the message lines under it, ended by the blank line.

#### Scenario: A file saved with -v time
- **WHEN** the user opens `bug.txt` written by `adb logcat -v time > bug.txt`
- **THEN** its rows show timestamp, level, module, pid and message columns

#### Scenario: A -v long record
- **WHEN** a file written with `-v long` holds a record whose message has three lines
- **THEN** it is one row whose message holds the three lines

### Requirement: Auto-detect knows every logcat layout
Auto-detect SHALL recognise each layout of the table above from the first lines of a file, as it recognises threadtime today, and SHALL read the file with that layout's built-in Log Format. "Log Format…" SHALL still let the user choose another; a file's chosen Log Format SHALL win over Auto-detect as today. A line that no layout reads SHALL stay one row with its whole text in MESSAGE.

#### Scenario: Copied from Android Studio
- **WHEN** the user pastes Android Studio's Logcat text into a file and opens it
- **THEN** Auto-detect reads it as "logcat (Android Studio)" and the package shows in a `package` column

#### Scenario: A brief file has no dates
- **WHEN** the user opens a file written with `-v brief`
- **THEN** its rows show level, module, pid and message, and the file carries the flag "No timestamps" as any file without dates does

### Requirement: Live Logcat reads with the layout it asked for
A Logcat whose Advanced options choose a layout SHALL read its lines with that layout's built-in Log Format, not with Auto-detect, so its columns are known before the first line.

#### Scenario: Live time layout
- **WHEN** a Logcat is followed with layout `time`
- **THEN** its rows have the columns of the "logcat (time)" format from the first line, with no tid column
