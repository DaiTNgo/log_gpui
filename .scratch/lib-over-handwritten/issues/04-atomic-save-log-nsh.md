# 04: Atomic save for log_nsh state files

**What to build:** log_nsh's own state files (Search History, prefs/settings, the Recent Opens list, and saved state that already writes whole files) are written through the helper from ticket 03, so a crash while saving never empties a user's history or settings.

**Blocked by:** 03 (Atomic save helper, used by log_core)

**Status:** ready-for-agent

- [ ] History, prefs and recent files save through the shared helper
- [ ] log_nsh's own whole-file writer is replaced by the shared helper
- [ ] File formats on disk are unchanged; existing files still load
