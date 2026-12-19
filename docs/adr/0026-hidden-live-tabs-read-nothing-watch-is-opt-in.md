# 0026. Hidden Live Tabs Read Nothing; Watch Is Opt-In

## Context

Rule 44 says only the open tab reads: a tab the user leaves stops reading at once, keeps its Line Indexes while they fit in the Warm Tab Budget, and is read again when chosen. On 2026-12-13 the user turned down "Live Log Spaces always run in the background" for its memory and CPU, and for the question it leaves ("the tab is closed, so where do I turn it off?").

Two things stood against the rule:

- log_nsh did not follow it. Every Live Log Space with a tab open was read and laid out again on every tick, shown or not; the Warm Tab Budget was a setting nothing read.
- A user on call wants to keep one important service read while looking at another, and to see that another tab has new lines.

A Remote Command (`kubectl logs -f`, `journalctl -f`, `adb logcat`) has no file to catch up from: stopping it kills the command and the lines it prints meanwhile are lost, and leaving it running without reading fills the connection until the command blocks, which can hang a program that prints its own log.

## Decision

**Rule 44 holds, in the code too.** A tab left stops reading and keeps its connection to the Device; chosen again it catches up from where it stopped (a Remote File from its Remote Cache and then only what is new on the Device, a Local Live File from the byte reached). Tabs left keep their Line Indexes within the Warm Tab Budget, the one left longest ago going Dormant first.

**A cheap New Lines Sign.** A Live tab left shows that its files grew, learned from their sizes alone (one `stat` per Device every 5 seconds), never by reading a line.

**Watch, opt-in, at most 3.** A switch per Live tab, from its menu or the status bar, keeps it reading while left, never Warm or Dormant, and counts new ERRORs (every LEVEL from ERROR up, ignoring the Filter) until the tab is seen. It is kept with the tab across restarts, read at startup, and off when the tab closes. A fourth is refused with a note.

**A Live Log Space with a Remote Command always reads while a tab of it is open.** It is the second exception to rule 44, made because the alternative loses lines. It shows the Watch sign, with a tooltip saying why, is not counted in the 3, has no switch, and has no limit of its own: the user opened each such tab, and closing it stops it. A Browser Console tab reads this way too, for the same reason: it has no file to catch up from. (A Local Command did too, until ADR-0032 removed it.)

**Agent Tabs follow rule 44.** An Agent Tab not shown reads only while an MCP call runs on it, catching up first; between calls it is Warm or Dormant like a user's tab. An agent that must keep listening turns on Watch (`open_tab` takes `watch`), within the same 3.

**One sign per tab**: Compare, then Watch (with the red count), then New Lines, then the Live dot.

## Considered Options

- **Every Live tab reads in the background**: rejected by the user (memory, CPU, nothing to turn off).
- **Read but do not lay out hidden tabs**: cheaper, but still reads and indexes lines nobody looks at, for every tab.
- **Stop a Remote Command when its tab is left and run it again from the time of its last line** (`journalctl --since`, `logcat -T`): rejected, it loses lines for commands that take no time (`tail -f … | grep`, a program printing its own log), and each kind of command needs its own way to resume.
- **Agent Tabs as automatic Watch**: rejected, it is reading the user did not turn on and cannot see.
- **A Watch limit of its own for Remote Command spaces or for agents**: not set; revisit with measurements.

- **Another exception (ADR-0039):** a Terminal Log Space whose command runs reads while a tab of it is open and is never Warm or Dormant, like a Remote Command; it shows the Watch sign with a tooltip saying why. An idle shell follows the rule.
