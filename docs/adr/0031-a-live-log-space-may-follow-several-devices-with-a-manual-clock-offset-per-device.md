# 0031. A Live Log Space May Follow Several Devices, With A Manual Clock Offset Per Device

_Changes L22 "One Device Per Live Log Space", L8 "Remote Clocks Are Not Adjusted" and the part of rule 52 that said a Live Log Space listens to one place._

## Context

A request in a microservice system crosses several services on several machines. A Live Log Space followed one place only (L22), so the user opened one Live Log Space per Device and switched between tabs to join the lines of one incident in their head. `docs/research/log-debugging-user-behavior.md` finds that merging several sources into one timeline is the first need when debugging, and "go back and forth between multiple windows" is where users complain (Barik, §5.3.1). The user chose this direction on 2026-12-13.

Merging Devices raises a problem L8 left alone: the clocks of machines differ by a few hundred milliseconds to a few seconds, so "sent, then received" can come out reversed on the timeline. Tempo advises widening its ±2 s window around a span for the same reason.

On 2026-12-15 the Device model (`docs/research/devices-sources-commands-concept-model.md` §11) made this computer a place like a Device ("this computer"), so there was no longer a reason to keep local files out of a Live Log Space that follows Devices. The need is real: the output of `flutter run` written to a file on this computer, next to the backend log on a server, on one timeline.

## Decision

**A Live Log Space follows Remote Files, Live Globs and Remote Commands on one or several Devices, and Local Live Files on this computer, on one timeline.** L22 goes. Each source (Remote File, Live Glob, Remote Command) carries its own Device; the Log Space keeps a table of Device → { connection, clock offset }. Local files are grouped under a place called "this computer", with a clock offset as a Device has. Filter, Bookmarks and Search stay one per Log Space.

**One connection per Device, shared between Log Spaces.** The Log Space only refers to it (L29 and the connection hub per Device already do this). Closing the last tab that uses a Device gives its connection back. A Device that drops, or reconnects, does so alone: only the files of that Device get the Break "disconnected" and "Reconnecting <Device>".

**Clock Offset: manual, per (Log Space, Device).** Each Device in a Log Space has an offset, 0 by default, set by hand in Sources with − and + in steps of 100 ms, within −1 hour to +1 hour, and kept with the Log Space across restarts. The same machine may need another offset in another Log Space, so the offset does not belong to the Device. The time used to order lines on the timeline, for Time Range, Go to Time and Time Delta is the time in the file plus the Device's offset; the time parsed into the Line Index is never changed, and changing an offset orders the timeline again in the background (as changing the Log Format does, rule 42). A line from a Device with an offset shows its adjusted time with the offset in its TIMESTAMP cell (`10:42:07.180 +1.20s`), and a switch "Times as in the file" shows and orders the lines by the original times without clearing the offsets. ⌘Z undoes the last change of an offset. **L8 becomes "no automatic adjustment; only the user's manual offset"**: the app never sets or changes an offset by itself, and does no timezone correction (an offset beyond ±1 hour is almost surely a timezone, which is out of scope).

**Sources.** A Live Log Space has a list of Sources, opened from its top bar: each Remote File, Live Glob and Remote Command with its name, Device, path or command, the state of the Device's connection and its offset. Unticking one hides its lines from the Main View and Bottom View but never stops reading it. "Add source…" opens the file picker with this Log Space chosen. The picker adds files of any Device, and local files, to any Live Log Space; the suggested name of a file on another Device carries the Device when the name is taken (`app.log@prod-2`) before the number rule (`app 2.log`) applies. The status bar names the Devices: each name when there are two or fewer ("Live · prod-1, prod-2"), their number above that ("Live · 3 Devices").

**Terminal (rule 52).** The Terminal never runs a command on this computer, so a local file is not a place to run on, and a Live Log Space of local files only has no Terminal. With exactly one Device (with or without local files) the Terminal runs on it, without asking, as before. With two or more Devices a Terminal Command runs on the Device of the selected line; with no line selected, or a line of a local file, the app asks which Device and remembers the answer for that Terminal until a line of another Device is selected.

## Considered Options

- **One Live Log Space per Device, with a merged "view" over them**: keeps the old code but loses the shared Filter, Bookmarks and Search, which is the reason for merging.
- **The offset kept on the Device**: the same machine may need different offsets against different machines in two Log Spaces.
- **Changing the parsed times (writing the offset into the Line Index)**: would lose the original time and make "Times as in the file" a re-parse; the offset is added when ordering and displaying instead.
- **One Terminal per Device**: the Bottom View would hold several Terminals, against "exactly one Terminal".
- **Keeping local files out of a Live Log Space that follows Devices (the first form of this change)**: dropped on 2026-12-15 with the Device model, see Context.
- **Guessing the offset** (for example aligning on a request ID), and **timezone correction**: out of scope; guessing needs Follow ID, which is set aside.

## Consequences

Remote Cache, Break "disconnected" and the status bar, which assumed one Device, now work per Device. A saved Log Space reads as before: every source keeps its Device and its offset is 0; one with several Devices, opened by a version that predates this decision, follows only the Device of its first source. An offset that is not 0 always shows next to TIMESTAMP and in Sources, so it is not forgotten.
