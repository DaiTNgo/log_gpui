# 04: At start, clear the unpacked Archive Entries and Remote Copies no Log Space uses

**What to build:** When the app starts, and after the saved Log Spaces are read, it removes from its own folders what nothing refers to: in the archive cache, the folders of Archives no Log Space reads (a changed Archive left its old folder), the entries no Log Space reads, and `.part` files; in the Device copies folder, the copies no Log Space reads and `.part` files. Today these are only removed when their Log Space is removed, so a killed app, a failed open or a changed Archive leaves them for good.

`log_core`'s archive cache already has a sweep; log_nsh calls it and adds the same for its Device copies. The sweep runs off the UI thread and never looks outside the two folders.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [ ] A `.part` file in either folder is gone after a start
- [ ] The folder of an Archive that changed on disk (another size or time) is gone after a start
- [ ] An Archive Entry or Remote Copy that a saved Log Space reads stays
- [ ] When `spaces.json` cannot be read, nothing is swept
- [ ] Nothing outside the archive cache and the Device copies folder is removed, whatever the saved Log Spaces say (a path with `..`, a path elsewhere)
- [ ] The first frame does not wait for the sweep
- [ ] Tests cover each line above on a temporary config folder
