# 11: A Log File's origin is one enum

**What to build:** Where a Log File comes from (disk, archive entry, Remote File with or without a glob, Remote Copy) is one value instead of several optional fields, so impossible mixes cannot be stored. Old saved sessions still load.

**Blocked by:** 03, 08

**Status:** ready-for-agent

- [ ] One origin enum replaces the optional path/remote/entry/glob/copy fields
- [ ] Session files written before load into the right origin (test with a saved fixture of each kind)
- [ ] No `is_some()` checks on the old fields remain
