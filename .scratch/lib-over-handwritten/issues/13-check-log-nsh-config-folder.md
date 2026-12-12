# 13: Check that log_nsh keeps its files in the session's folder

**What to build:** Confirm whether the folder log_nsh's Open picker uses for its own files (Recent Opens and the like) is the same folder the session and Log Spaces use, on macOS, Windows and Linux, with and without the config-folder overrides tests use. If they differ, make both use one function, without moving existing users' files (or migrate them).

**Blocked by:** None (can start immediately)

**Status:** needs-triage

- [ ] Findings written under Comments: the folder each one gives on each platform
- [ ] If they differ: one function, and a plan for files already on disk
