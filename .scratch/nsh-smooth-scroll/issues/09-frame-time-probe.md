# 09: Frame times in the real window

**What to build:** We know whether scrolling holds 120 fps, with numbers. Nothing in this review measured a frame: only open time and row reads.

- A probe (an env switch or a bench in `crates/log_nsh/bench/`) that scrolls a large Log Space by wheel steps and by dragging the bar, and reports frame times (median, p99, frames over 8.3 ms): build of the rows, layout, text shaping.
- Run it on macOS, and on the Windows 11 Cloud PC without a GPU (WARP), which is where the app is used.
- From the numbers: is the cost in the app's rows (many text spans per MESSAGE with Syntax Color, a `format!` test id per cell) or in nsh.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** 01

**Status:** needs-triage

- [ ] A command prints frame times for a scripted scroll of a 1M-row file.
- [ ] Numbers for macOS and for the Cloud PC are in this ticket.
- [ ] Follow-up tickets for what the numbers show.

## Comments

- 2026-12-13: Not started. Type: research.
