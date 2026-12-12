# 07: OS calls and secrets via existing APIs

**What to build:** Three small hand-rolled OS pieces use APIs already available:
- A secret (password, passphrase) is wiped with `zeroize` instead of an unsafe `fill(0)` the compiler may remove.
- Free disk space before a Remote Copy is read with `statvfs` (unix) and `windows-sys` `GetDiskFreeSpaceExW` (Windows), instead of running `df` and parsing its output or declaring the Windows function by hand.
- Opening a file from the Terminal uses nsh-core's `open_path`, as revealing a file already uses `reveal_path`.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] No `unsafe` byte fill for secrets remains
- [ ] Free space needs no child process and no hand-written `extern` block
- [ ] The Terminal opens files through nsh-core
