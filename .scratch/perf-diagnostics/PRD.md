# Performance Monitor and Diagnostics in log_nsh

Measuring the app today needs a terminal: `NSH_FPS=1 RUST_LOG=nsh::fps=info` at launch (the scroll-bar drag of `nsh-smooth-scroll` ticket 11 was measured that way, three runs with the user dragging by hand). On the Windows Cloud PC, where the app is used, nobody has run it (`nsh-smooth-scroll` ticket 09 is still open for that). After a release, a user who finds the app slow or broken has no way to give us numbers.

Goal:
- Anyone turns the nsh performance monitor on from Settings or the Palette, while the app runs.
- A user saves a diagnostics file that they read before they send it, and attaches it to a report. Nothing leaves the machine on its own.

Facts this rests on (2026-12-13):
- nsh 0.8.1 turns its monitor on and off, and sets how it shows (panel, frame rate only, hidden), at run time, from Rust, on macOS and Windows. While on, it logs one `nsh::fps` line a second (main thread per frame, gaps, frames over budget, engine commits, mount items, CPU, memory). It measures nothing while off.
- The app keeps its own log in memory (the ring the MCP `app_logs` tool reads): info and above from anywhere, so the `nsh::fps` lines land there while the monitor is on. Rule of that log: names, paths and counts only, never the content of the user's logs, passwords or tokens.
- Settings are a table of definitions with a Choice kind (as Density).

Privacy: a log viewer reads sensitive logs, often on corporate machines. No telemetry, no upload. The diagnostics file holds no line of any log the user opened.

Tickets are in `issues/`.
