# 06: Opening the app again does not index the files again

**What to build:** A Log Space read before opens from the Index Cache. `log_core::index::cache` (change `persist-line-index`) keeps what Indexing built on disk and checks it against the file's Fingerprint; `log_gpui` used it, `log_nsh` does not: `formats::parsed_as` always calls `IndexedFile::index_now`.

- Open through the Index Cache when the file is worth one (`WORTH_TIME`, `WORTH_BYTES`); write it after Indexing; keep within the limit, with the open tabs' files kept.
- Where it lives (`log_nsh` data folder, see the disk-writes tickets), the Settings switch and limit, and the sweep at start.
- Measure first with a Log Format (no fast reader): that is where Indexing is slow.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** needs-triage

- [ ] A 1M-row file read with a Log Format opens again in a fraction of its first open.
- [ ] A file that changed (appended, replaced) is not read from a stale cache.
- [ ] The cache stays within its limit and is removed with its Log Space's data.

## Comments

- 2026-12-13: Not started. With Auto-detect and the fast reader Indexing is 0.18 s per 100 MB, so the gain there is small; not measured with a Log Format.
