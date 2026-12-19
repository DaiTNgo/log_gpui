## Context

After `adb-logcat`, a Logcat runs `logcat -v threadtime -v year -v zone -b <buffers> -T <since>`, with `-v uid` and the AppSet (its decision 15) when apps are set. Its lines are read by the built-in "logcat" Log Format (`LOGCAT_TEMPLATE`, `crates/log_core/src/log_format.rs`; listed in `crates/log_nsh/src/formats.rs` with glob `logcat*`) and by Auto-detect's `RE_LOGCAT` (`crates/log_core/src/parser/text.rs`), both threadtime only.

The OpenLog description wants two kinds of users served: one who picks a phone and an app, and one who knows `adb logcat` and wants its options. A Remote Command typed on the ADB Device (adb-logcat decision 8) already runs anything, but loses resume, AppSet, process names and the Logcat's own columns.

## Goals / Non-Goals

**Goals:**
- A user who never opens Advanced… sees nothing new and keeps every feature.
- A user who sets options gets exactly the command they chose, shown before Save.
- Every feature that depends on what a line carries knows it from the options and greys with a reason, never disappears and never shows wrong data.
- Any logcat layout opens with columns, in a file and live, through one set of built-in Log Formats.

**Non-Goals:**
- Choosing logcat options for a one-off read (`-d`, `-L`, `-S`): those have their own commands (adb-logcat decision 16).
- Reading `-B` binary logcat.
- A process name column (ADR-0007), except the `package` column of Android Studio's copied text, which is text the line holds.
- Statistics or filters built on device-side filtering.

## Decisions

### 1. The options are fields, and the app builds the command

Advanced is fields (filter on device, time, layout, extra arguments), not one free command line. From the fields the app knows what each line carries, so the greying in decision 3 is certain rather than guessed from lines. Extra arguments are the one free field, for options the fields do not cover; they are checked (decision 2) and added last.

*Alternative:* a free logcat command line, with the app reading its `-v` words. Rejected: options can be spelled many ways (`-vtime`, `--format=time`, `-v time,usec`), and a wrong reading would grey the wrong features or show wrong columns. The free command stays available as a Remote Command, without Logcat features.

### 2. Refused options, with the reason in the field

The arguments are split as a shell does, by a small splitter in `remote/command.rs` (single and double quotes, backslash; no new dependency), and each word is checked against a short table: options that write to the device's files, change or report on the buffers, read once and end, colour or binary output, and those the fields own (`-b`, `-T`, `--uid`, `-v` layout and time words). The words are sent in the `shell,v2,raw:` command each quoted by the existing `shell_quote`, never as a line for the device's shell, so `;` or `&&` in them stays text.

### 3. What a line carries, as one value

`LogcatShape { date: bool, pid: bool, tid: bool, tag: bool, uid: bool, uptime: bool }` comes from the layout and time options. Features ask it, not the layout name:

| Feature | Needs | Greyed text |
|---|---|---|
| App field, AppSet, process names | pid | "the app filter needs a pid on each line: layout tag has none" |
| Hide tag / Show tag on the Logcat's rows | tag | "this Logcat's lines have no tag column (layout process)" |
| Resume by time after a lost connection | date | "on reconnect this Logcat reads from then on: lines in between may be missing" |
| Time Range, Go to Time, Time Delta, merged timeline | date or Arrival Time | never greyed (decision 4) |

Greying, not hiding: a feature that vanishes when an option is set reads as a fault, and the tooltip tells the user which option to change to get it back.

### 4. Arrival Time for lines without dates

Lines with no date (brief, tag, process, thread, raw; "since boot") take Arrival Time, as a Local Live File does: each line the time the app read it, the lines of the first read (`-T <n>`) the start time. This keeps the timeline features working, only less exactly, instead of greying five features. A file opened later with such lines has no Arrival Time (it is not being followed) and carries "No timestamps" as today.

Resume by time needs the device's own time of the last line, which Arrival Time is not; so a dateless Logcat restarts from "now" on reconnect (`-T 1` and a Break "lines may be missing").

### 5. One set of layouts for files and for live

Each layout is a built-in Log Format in `formats.rs` (ids `builtin-logcat-time`, `-brief`, `-process`, `-tag`, `-thread`, `-long`, `-studio`), templates built on a shared logcat date token that takes year/zone/fraction/epoch, and `(?:%{UID}\s+)?` before the pid. Auto-detect's logcat regex becomes one per layout, tried in order threadtime, time, studio, brief, thread, process, tag. A live Logcat with an Advanced layout sets its source's Log Format to the layout's format, so its columns are fixed from the first line (no detection on a stream).

The layout samples in `crates/log_core/src/adb/testdata/logcat_*.txt` are written by hand from the documented format, NOT captured on a device or copied from Android Studio (see the README there): tasks 1.2 and 1.3 stay open for a real capture, and what is guessed (the place of `-v uid` outside threadtime, Android Studio's exact columns, its Compact view, which is not read) is listed in that README.

`long` needs multi-line records. Finding of spike 1.2: the Line Index has no record reader (a stored line is a row; what groups lines is the Parent Line and its Continuation Lines), so no pre-step is needed: the `logcat (long)` format reads the `[ … ]` header line (time, pid, tid, level, tag), and the message lines and the blank line that ends the record have no time, so they are the header's Continuation Lines and take its values (Rule 19). A record is one block (the Inspector shows it whole, Filter and Highlight Rules treat it as one), its message lines being rows under the header row, not joined into one row: joining would change the stored text and the line numbers.

### 6. Device filters are the user's, and said

A filter on the device drops lines before they reach the app. Sources says so apart from the Filter section, so that clearing the Filter and seeing nothing new is not taken for a fault. The filter spec words are checked to be `Tag:Level` with Level in `VDIWEFS` or `*`.

## Risks / Trade-offs

- [A `-v` word logcat on an old Android does not know (`usec` before 7, `--regex` before 8)] → logcat fails at once; the Logcat ends with logcat's own message and "pixel-7 (Android 6) does not take -v usec". The Advanced fields grey words the connected device's Android version lacks, from a small table (spike 1.1).
- [Device-side filters drop lines the user later wants] → the Sources note; Edit… changes it in place.
- [Arrival Time hides a phone's real ordering under USB bursts] → lines of one Logcat keep logcat's order; only their place among other sources is approximate, and the TIMESTAMP cell shows it in italics.
- [Auto-detect mistakes `tag` lines (`I/Tag: msg`) for another log] → layouts are tried after the specific ones and need most of the first lines to match, as today.

**Android release table** (`FIRST_RELEASE` in `crates/log_core/src/adb/advanced.rs`; **from AOSP history, not verified on emulators**: task 1.1 stays open until Android 7, 10 and 14 are tried). The first release (major number of `ro.build.version.release`) that takes the option; an empty or unknown release is taken to take everything. When unsure the table is low, so a word is greyed only when it is nearly certain to fail:

| Option | First release | Notes |
|---|---|---|
| `-v usec` | 5 | the first draft of this design said 7: check on the Android 7 emulator and an older one if there is one |
| `-v nsec` | 7 | |
| `-v monotonic` | 7 | |
| `--pid` | 7 | |
| `-e` / `--regex` | 7 | the first draft said 8 |
| `-v epoch`, `-v year`, `-v zone`, `-v uid`, `-T` | not checked | the plain Logcat already sends year, zone and uid; those that do not know them fail at once with logcat's own message |

## Migration Plan

The source spec and Device Settings › Logcat gain an `advanced` block, `serde(default)` empty; older data reads as no Advanced options. Nothing to move.

## Open Questions

- Should the extra arguments field exist at all in a first version, or only the fields? It covers `--pid` combos and newer options, but most needs are in the fields.
- Android Studio's copied layout changes between Studio versions (Standard, Compact, with or without the package): which forms to read is fixed from samples in spike 1.3.
