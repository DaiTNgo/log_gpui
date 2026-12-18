# 0036. A Live Log Space Shows Its Rows In The Order Received By Default

_Change `row-order`. Changes ADR-0031 where it said the files of a Live Log Space are merged on one timeline by timestamp: that is now the Row Order Time, which the user chooses._

## Context

A Live Log Space that follows several files merged them by timestamp. Whenever one file's lines arrive later than another's, which is almost every tick, they land among the rows already shown. The Log Space is then built again from scratch (the first new line sorts before the last row), up to `files × Live Window` lines, and the rows on screen move. `live-keep-place` keeps the line being read in most cases, but at high rates nsh still loses the place, and the build costs CPU on every tick.

Users who follow several Devices also want to see lines in the order they came, the way `tail -f` and logcat show them. With that order the user sees which Device lags: its lines come in late, in a block, at the end. A merged timeline hides that, because it puts the late lines back where the clock says they belong.

A Static Log Space has the opposite need. A set of rotated files (`app.log.2`, `app.log.1`, `app.log`) is already in order, file after file, so merging it by time adds nothing.

## Decision

**A Live Log Space starts with the Row Order Received, and a Static Log Space with Auto.** Row Order is a setting of each Log Space (Received, Time, File, Auto), kept with it across restarts. The user turns on By time in the Log Space menu to get the merged timeline of ADR-0031; Clock Offset then shows and applies. The choice is per Log Space, not app-wide: the same user follows a fleet live and reads rotated archives statically.

In Received, the lines of one tick are sorted by their own time, without the Clock Offset, and added at the end. A build only adds rows at the end or drops them from the front, so a tick is never a full build. The app records the order lines arrived in (16 bytes a line) in every Row Order, so switching between Received and Time loses nothing, and the line being read and the selected line are kept across the switch.

Lines that come in behind the newest line above them are **Late Lines**: their TIMESTAMP cell is muted with ↩, and a tooltip says how late. They show in any Row Order that is not Time.

## Considered Options

- **Keep Time as the default and add Received as an option**: the rows would still move on almost every tick of a Log Space with several files, and every user would pay the build cost until they found the setting. The cost and the jitter are the reason for the change.
- **Order by pure arrival within a tick**: the pump reads file by file, so a tick would show a block of one file followed by a block of the next, which is neither readable nor the true order of arrival. Sorting a tick by its own time keeps what is readable and costs nothing.
- **An app-wide setting**: see above; one user needs both orders at once.
- **Mark Late Lines only, keep merging**: the build would still be a full one on every tick.

## Consequences

- Someone who always had a merged timeline sees lines out of time order at first. The Order item sits in the Log Space menu, and the first Late Line shown can carry a one-time hint ("Lines are shown as received. Order → By time to merge by time").
- Code that assumed rows are in time order has to check it: Go to time, the first and last time of the space, Time Gap and the Inspector's Time band (the `row-order` spec lists each).
- Tests that assert time order in a Live Log Space set Time explicitly, or expect Received.
- The arrival order is not kept across restarts: Live lines are not either (L10). It lasts while a tab is Dormant and goes when the last tab of the Log Space closes.
- A trim of the Live Window in Received is still a full build, once per 10% of a Live Window, as before.
- "Copy as one file" writes the rows in the order shown, with a companion that keeps each line's Source File, so a copy of a Received space opens as a Static Log Space in the same order.
