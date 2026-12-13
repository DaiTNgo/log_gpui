# 04: Diagnostics always carry recent frame times

**What to build:** A user who never turned the monitor on still sends frame times of the last minutes: the monitor runs hidden from launch (when Settings says Off), its lines kept in the in-memory log as today, and Save Diagnostics includes them.

Only if ticket 02 finds the hidden monitor cheap enough (its decision). If not, close this ticket with that reason.

- The setting's Off then means "not shown"; a user who wants no measuring at all gets a way to say so (an option, or a fourth choice), as ticket 02 decides.
- The in-memory log keeps the frame-time lines without pushing out the warnings and errors (their own share of the ring, or a ring of their own).

**Blocked by:** 02, 03

**Status:** wontfix (closed 2026-12-13). Ticket 02 measured a hidden monitor at about 3 % of a core idle (off: about 0.02 %), so it does not run hidden by default. Reopen if nsh gets a cheaper hidden mode that samples process and GPU rarely (idle under about 0.3 % of a core). Save Diagnostics (ticket 03) already includes `nsh::fps` lines when the user turned the monitor on, and says so when it was off.

- [ ] Launched with default settings, used for a minute, Save Diagnostics holds frame times of that minute.
- [ ] The app's CPU while idle and its frame times while scrolling are within what ticket 02 accepted.
- [ ] Warnings and errors from launch are still in the file after an hour of frame-time lines.
