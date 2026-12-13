# 07: On Windows, what the app caches is kept out of the roaming profile

**What to build:** The app's folder is split in two: settings and saved Log Spaces stay in the config folder, and the data that can be large and made again (the archive cache, the Device copies) goes to a cache folder. On Windows the cache folder is under `%LOCALAPPDATA%`, so gigabytes of logs do not travel with a roaming profile (the target is a Windows 11 Cloud PC). On macOS and Linux the two may stay the same folder. An env var overrides the cache folder like the config one, and `LOG_NSH_CONFIG_DIR` alone still moves both, so tests keep working.

Saved Log Spaces that point at a copy in the old place open after the upgrade: at first start the old archive cache and Device copies are moved to the new folder (or, when a move fails, read from where they are), and the saved paths follow.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [ ] On Windows, a new Archive Entry and a new Remote Copy are written under `%LOCALAPPDATA%`, and nothing large under `%APPDATA%`
- [ ] Settings, `spaces.json`, history and the rest of the small files stay where they are
- [ ] A Static Log Space saved before the change, reading a Remote Copy in the old folder, opens after it
- [ ] Removing a Log Space still clears its copies in the new folder, and only there
- [ ] With only `LOG_NSH_CONFIG_DIR` set, both folders are under it
- [ ] Tests cover the folder choice per platform and the move of an old copy
