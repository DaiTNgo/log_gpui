# 05: Unpacking an Archive keeps within the disk

**What to build:** Before an Archive is unpacked, the app compares what its entries will take with the free space of the disk the archive cache is on, and refuses with a note that says how much is needed and how much is free, instead of filling the disk. The archive cache also has a limit for all it holds (a setting, with a default): when a new Archive would pass it, the entries opened longest ago that no Log Space reads go first; entries a Log Space reads never go.

An entry whose size is not known before unpacking (a lone `.gz`, `.zst`, `.xz`, `.bz2`) is checked as it is written: unpacking stops, and leaves nothing, once the free space falls under a floor.

**Blocked by:** 04

**Status:** resolved

- [ ] Opening an Archive whose entries need more than the free space shows a note with both sizes, and writes nothing
- [ ] A lone compressed file that turns out larger than the free space stops with the same note and leaves no part of it
- [ ] Past the limit, entries no Log Space reads go, oldest use first; the Archive just opened and entries of open Log Spaces stay
- [ ] An entry dropped this way is unpacked again when its Log Space is opened (this already works: check it still does)
- [ ] The limit shows in Settings with the space the cache takes now
- [ ] Tests cover the refusal, the stop halfway and the order entries go in
