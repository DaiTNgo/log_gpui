# 03: Atomic save helper, used by log_core

**What to build:** One helper in log_core writes a file through a temp file in the same folder and `tempfile`'s `persist`, so a crash or a second process never leaves a half-written or swapped file. Every state file log_core keeps goes through it: the session file, the app's known hosts, the server list, Remote Cache meta, the Index Cache, picker state and the archive cache. Today five places each hand-roll temp-then-rename with fixed temp names (which collide between processes) and no fsync, and the session file, known hosts and server list are written in place.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] One helper; the five hand-written temp-then-rename copies are gone
- [ ] The session file, known hosts and server list are written atomically
- [ ] Temp names are unique per write; data is flushed before the rename
- [ ] A test shows the old file survives a write that fails midway
- [ ] Files that belonged only to the dropped Scratch feature are left alone (see the 2026-12-07 decision: no Raw View, no Scratch)
