# 06: Newline search via memchr

**What to build:** Finding and counting line breaks on the live and remote paths (the live splitter, Full Read, backward reading, line counting while decompressing, size estimates) uses `memchr` / `memrchr` / `memchr_iter`, already a dependency, instead of byte-by-byte iteration. Behaviour is identical; following a busy Live Log Space costs less CPU.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] No byte-by-byte search for `\n` remains on those paths
- [ ] Existing live, full-read and backward tests pass unchanged
- [ ] A short before/after measure of the live splitter on a large buffer is noted in the ticket
