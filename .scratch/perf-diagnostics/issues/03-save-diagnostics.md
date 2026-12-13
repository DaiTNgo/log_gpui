# 03: Save Diagnostics

**What to build:** A user saves a diagnostics file to attach to a bug report. "Save Diagnostics…" (Palette, and a button in Settings) asks where to save (a dated name by default), writes a plain text file, and shows it in Finder / Explorer. The user can read all of it before sending it anywhere.

What it holds:
- App version and build (release or dev), OS and version, the renderer (GPU or WARP / software), the display's refresh rate, window size.
- For each open tab: kind (file, Log Space, Live), size and row count, Log Format name, whether Live. Paths are shown as file names only, unless the user ticks "include full paths".
- Settings that differ from their defaults.
- The latest `nsh::fps` lines, when the monitor was on (with a line saying it was off otherwise, and how to turn it on: ticket 01).
- The warnings and errors of the app's in-memory log since launch (the last N).

Never in it: any line, text or value of a log the user opened, Search text, Highlight Rule patterns, passwords, tokens, host names of Devices (count them instead).

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] The command writes the file and reveals it, on macOS and Windows.
- [ ] A test opens a file with known secret-looking content, a Search and a Device, saves diagnostics, and finds none of that content, query, password or host in the file.
- [ ] With the monitor on for a while, the file holds its recent lines; off, it says so.
