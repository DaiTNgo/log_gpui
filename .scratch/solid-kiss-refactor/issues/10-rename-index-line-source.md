# 10: Rename the index's LineSource

**What to build:** The random-access byte source of the Line Index no longer shares its name with the Live line source, so a reader never confuses the two.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The index trait has a distinct name (e.g. ByteSource)
- [ ] log_core and log_nsh build; index tests pass
