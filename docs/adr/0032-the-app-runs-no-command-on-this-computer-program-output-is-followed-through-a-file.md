# 0032. The App Runs No Command On This Computer; Program Output Is Followed Through A File

_Supersedes ADR-0027 for this computer: there is no Local Command. Remote Commands on an SSH Device are unchanged._

> **Superseded in part by [ADR-0039](0039-the-app-runs-on-this-computer-only-what-the-user-types-into-a-log-terminal.md)** (2026-12-19): the app now runs on this computer the commands the user types into a Log Terminal. "Follow output of a program…" was removed on 2026-12-19 (the Terminal… entry replaces it); the Arrival Time of lines without a timestamp stays as decided here.

## Context

While developing, the log is often the output of a program on this computer (`flutter run`, `cargo run`, `npm run dev`), and that output usually has no timestamp. ADR-0027 let the app run such a program as a Local Command and read its stdout and stderr in a Live Log Space, the way a Remote Command is read on an SSH Device.

On 2026-12-15 the Device model (`docs/research/devices-sources-commands-concept-model.md` §11) made this computer a place like a Device. The user then chose that the app should not run commands there at all.

## Decision

**The app runs no command on this computer.** There is no Local Command, no Device Shell and no Terminal for it, and an agent has nothing to run there (ADR-0025's "no shell text of the agent's own" is no longer needed for this computer). ADR-0027 no longer applies. A Terminal Command never runs on this computer (rule 52), as before.

**This Computer is a place that only reads files.** It is not a Device: it has no Connection Type, no Settings, no tab and no Connect, and it has no row in the Devices dock (2026-12-16: Open Files already covers it). It is named by the operating system ("This Mac", "This PC"). Its files are opened or followed from the this-computer section of the Open picker.

**Program output is followed through a file.** The user runs the program in their own terminal and writes its output to a file (`flutter run 2>&1 | tee -a app.log`); the app follows that file as a Local Live File, also before the file exists. (Removed 2026-12-19: the picker no longer has "Follow output of a program…" and shows no sample command; the user runs `tee` on their own.)

**A followed file with no timestamp gets an Arrival Time.** Without one, the lines of `print` or `console.log` would sit at the end of the timeline and could not be read beside the server's log. Each new line takes the time the app read it, and the lines already in the file when Follow starts take the Follow start time; the text of the line is unchanged. It is decided once per Generation, at its first batch: a file with a recognised timestamp keeps the old rule (a line without one is a Continuation Line of the line above it).

## Reasons

- **Per-OS shell differences.** Running a command through the user's shell and stopping all it started needs separate code for each system: `$SHELL -lc` and a process group on macOS and Linux, PowerShell and a Job Object on Windows, each with its own quoting, profile loading and signals.
- **`flutter run` needs stdin.** A Local Command has its stdin closed, so `flutter run` loses hot reload (`r`, `R`) and every other key. The user keeps the terminal they already use.
- **Agent risk.** A command that an agent can start on this computer is the widest hole in ADR-0025. With no command run here there is nothing to guard.
- **The program lives on its own.** The program keeps running when the app quits and the file is still there when it opens again; a Local Command stopped with the app and, under ADR-0027, did not run again by itself.

## Considered Options

- **Keep the Local Command and give it a terminal (a pty) for stdin**: removes the `flutter run` problem but adds a terminal emulator and more per-OS code, and keeps the agent risk.
- **One "Command Source" for Remote and Local Commands, on every Device**: the shared rules would hide that the local half is the costly one.
- **A Terminal for this computer**: the Terminal is for causing log lines on a Device while reading them (rule 52); a shell on this computer is the user's own terminal.
- **Arrival Time for every line without a timestamp**: would cut a stack trace from its parent line in a file that has timestamps. Rejected; it is decided per Generation.

## Consequences

- Windows PowerShell 5.1 writes `>` and `Tee-Object` as UTF-16, and the app reads UTF-8 only. A local file that starts with a UTF-16 byte order mark is reported ("This file is UTF-16") with how to write it again as UTF-8, instead of showing garbage. Reading UTF-16 is out of scope. A UTF-8 byte order mark is dropped from the first line.
- A program may hold its output back when it writes to a pipe (Python needs `-u`); the box that said so went with "Follow output of a program…" (2026-12-19).
- An Arrival Time is the time the app read the line, so it is off by up to about 250 ms (the file is polled), and a whole batch shares one time. It is shown in muted italics in TIMESTAMP and flagged "Arrival time" on the file; it is kept while the tab goes Dormant and goes when the last tab of the Log Space closes. When these files are merged with Devices, the Clock Offset of this computer sets its time against theirs (ADR-0031).
- A file whose first batch holds timestamped lines uses them for the whole Generation, so an output line without one (a `print` among framework log lines) is a Continuation Line there.
- Existing Log Spaces that hold a Local Command lose it. Rules 24, 44 and L13, and the entries for Live Log Space, Run, Live Window, Remote Cache and Watch, no longer name it. The Remote Command rules (a Run, a Generation per Run, Restart, always reading while open) stand for SSH Devices.
