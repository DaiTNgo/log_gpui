# 06: Opening the app again does not index the files again

**What to build:** A Log Space read before opens from the Index Cache. `log_core::index::cache` (change `persist-line-index`) keeps what Indexing built on disk and checks it against the file's Fingerprint; `log_gpui` used it, `log_nsh` does not: `formats::parsed_as` always calls `IndexedFile::index_now`.

- Open through the Index Cache when the file is worth one (`WORTH_TIME`, `WORTH_BYTES`); write it after Indexing; keep within the limit, with the open tabs' files kept.
- Where it lives (`log_nsh` data folder, see the disk-writes tickets), the Settings switch and limit, and the sweep at start.
- Measure first with a Log Format (no fast reader): that is where Indexing is slow.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** resolved

- [x] A 1M-row file read with a Log Format opens again in a fraction of its first open.
- [x] A file that changed (appended, replaced) is not read from a stale cache.
- [x] The cache stays within its limit and is removed with its Log Space's data.

## Comments

- 2026-12-13: Not started. With Auto-detect and the fast reader Indexing is 0.18 s per 100 MB, so the gain there is small; not measured with a Log Format.
- 2026-12-13: Done (branch `nss/06`). `log_nsh/src/index_cache.rs` opens every local file (Auto-detect or a Log Format) through `log_core::index::cache`: `formats::parsed_as` / `parsed_along` -> `index_cache::indexed`. A cache of the file as it is (Fingerprint and content key match) is taken and read on from its end (`IndexedFile::extend`); a file written on by more than it held, shrunk or rewritten is indexed again. Written after Indexing when it took `WORTH_TIME` (1 s) or the file has `WORTH_BYTES` (64 MB), on a thread of its own; written again when it grew by more than `REWRITE_GROWTH` (10 %). Each write keeps the folder within the limit, never dropping the files of the open tabs (`loaded` Log Spaces) nor the other files of the Log Space being opened.
  - Measured (`index_cache::tests::probe_open_from_the_index_cache`, `--release`, 107 MB, 1,010,310 lines, Log Format `%{TIMESTAMP:timestamp} %{LEVEL:level} %{NOTSPACE:module} %{GREEDY:message}`, macOS, warm disk cache): **before** Indexing 1.19 s; **after** opened from the cache 8 ms (index.bin 18 MB, written in 23 ms); 1 % appended, from the cache and read on: 47 ms. Auto-detect (fast reader) indexes the same file in 0.10 s, so the cache matters there only past ~1 GB.
  - Where: `index-cache/` under `picker::cache_dir()` (the config folder on macOS/Linux, `%LOCALAPPDATA%\log_nsh` on Windows, as ticket disk-writes 07; `LOG_NSH_CONFIG_DIR` / `LOG_NSH_CACHE_DIR` move it). Never `log_core`'s `app_data_dir()`.
  - Removed with its data: when a removed Log Space's Undo ends (`space_cleanup`), the caches of its files that no other Log Space reads go (local files, Remote Copies, Archive Entries); the files themselves stay. At start, the disk sweep (`disk_sweep::sweep_index_cache`) drops the caches of files no saved Log Space (nor open tab) reads, those not opened for `MAX_AGE` (14 days) and broken ones.
  - Decisions: Settings > Memory > Disk, under Archive Cache Limit: **Index Cache** switch, default **on** (off deletes the whole folder), and **Index Cache Limit**, default **1,024 MB** (`log_core::index::cache::DEFAULT_LIMIT_MB`; 18 MB per 100 MB of log, so ~5 GB of logs). Kept in `settings.tsv` like every setting, also in the Command Palette's settings list. The limit has no "0: no limit" (the switch turns it off); 0 counts as 1 MB. The cache is off until the window reads the setting (`index_cache::install`, before the saved Log Spaces are read), so unit tests and code outside the app only index.
  - Tests: `index_cache::tests` (same lines from the cache, appended, replaced/cut, other Log Format, limit with open files kept, sweep and removal), `disk_sweep::tests::the_index_caches_of_files_no_saved_log_space_reads_go`, `space_cleanup::tests::the_index_caches_of_the_files_no_one_else_reads_go_with_it`, `tests/settings.rs::the_index_cache_is_on_with_a_limit_and_switched_off_it_is_deleted`.
  - Not done / not verified: Live Log Spaces (`live/held.rs`) still index without the cache; timing of a whole `Space::open` (count, widest) from the cache and a cold-disk open were not measured; not run in the real window nor on Windows. A file opened during the start sweep whose Log Space is not saved yet may lose its fresh cache (it is written again next time). The Fingerprint checks identity, size and the first/last bytes only: a file rewritten in its middle with the same size, ends and inode would be read from a stale cache (as in `log_gpui`).
