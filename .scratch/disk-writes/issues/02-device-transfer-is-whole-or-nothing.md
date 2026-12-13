# 02: A file read from a Device is saved whole or not at all

**What to build:** Every read of a file from a Device to this computer (Download, Open in full, Open a copy) writes to a temporary `.part` file next to the target and renames it when every byte is there. A read that fails, or whose connection drops, leaves nothing at the target's path and no `.part` file. A target that already exists is replaced only by a whole file. Both remotes (SSH and the fake) behave the same.

No fsync is needed: these are copies that can be read again.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [ ] A read that fails halfway leaves no file at the target path and no `.part` file
- [ ] A read that fails halfway over an existing target leaves the old file as it was
- [ ] While a read runs, the target path never holds a part of the file
- [ ] A `.part` file left by an app that was killed is not opened as a log (ticket 04 removes it)
- [ ] Tests cover a failing read with the fake remote
