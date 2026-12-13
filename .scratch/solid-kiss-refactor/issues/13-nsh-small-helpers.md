# 13: log_nsh: small shared helpers

**What to build:** Repeated snippets become one helper each: plural of a count, the current view key, reading and writing a small config file (folder created, atomic write, errors logged not dropped), and one escape/unescape pair for tab-separated state (keeping the `\r` escape). File formats do not change.

**Blocked by:** None (can start immediately). Commit the pending Bottom View work first; this touches it.

**Status:** ready-for-agent

- [ ] Plural, view-key, config-file and escape helpers exist once and every copy uses them
- [ ] Existing config, history and kept-bookmark files load unchanged
- [ ] Tests of the touched features pass
