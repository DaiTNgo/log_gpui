# 11: Merge small duplicated helpers

**What to build:** Small helpers written more than once exist once, with no behaviour change:
- FNV-1a hashing (five copies): one internal function. Its output names folders and cache entries on disk, so it must stay bit-identical, including the variant with a separator byte.
- POSIX single-quote shell escaping (two copies).
- `~` expansion (two copies).
- Middle-ellipsis short text (two copies).
- Archive and compression detection by magic bytes (two lists).
- The checkbox drawn in three log_nsh panels.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Each helper has one definition
- [ ] A test pins FNV-1a outputs for a few known inputs before and after
- [ ] Existing Remote Cache, Index Cache and archive cache folders are still found after the change
