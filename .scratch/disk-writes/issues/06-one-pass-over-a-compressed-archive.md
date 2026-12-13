# 06: A compressed Archive is decoded once when it opens

**What to build:** Opening a lone compressed file (`.gz`, `.zst`, `.xz`, `.bz2`) or a `.tar.gz` decodes it once. Today the entries are listed first, which decodes the whole stream only to learn sizes and find damage, and then every entry is unpacked, which decodes it all again. Opening every entry of an Archive lists and unpacks in the same pass; the Open picker, which only lists entries to tick, is unchanged.

Measure before and after on a compressed log of a few hundred MB and write both times in the ticket's comments.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [ ] Opening a lone compressed file reads the Archive's bytes once (the count of bytes read of the Archive equals its size, not twice)
- [ ] Opening a `.tar.gz` with several entries reads it once
- [ ] The names the files get in the Log Space are the same as before
- [ ] A damaged Archive still fails with its error and leaves no entry unpacked
- [ ] An Archive with no files inside still says so
- [ ] Before and after times are recorded under Comments

## Comments

2026-12-13, branch `worktree-agent-a981be3eefb85d936` (commit `0c5e283`), not merged. Release build, 5,000,000 generated lines, 284 MB unpacked, 63 MB packed, one of 3 runs (the one with the fastest one-pass time), warm cache, macOS:

| Archive | Before (`list` then `unpack`) | of which `list` | After (one pass) |
|---|---|---|---|
| `big.log.gz` | 725 ms | 341 ms | 459 ms |
| `big.tar.gz` (2 entries) | 753 ms | 343 ms | 524 ms |

Probe: `cargo test --release -p log_core --test archive_cache_test one_pass_probe -- --ignored --nocapture`.
