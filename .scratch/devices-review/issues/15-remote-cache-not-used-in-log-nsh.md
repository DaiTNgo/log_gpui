# 15: log_nsh has no Remote Cache

**Status:** in-progress (built on branch claude/reverent-napier-d68ef4; the 6.1 measurements left)

**Blocked by:** None

## What happens

CONTEXT.md **Remote Cache** and rule 43 ("Text Stays On Disk"): the lines a Remote File or Remote Command received are kept on disk while a tab shows it, read through a Line Index like a local file, so text stays out of memory and a Dormant tab shows its lines again at once (then only what is new on the Device).

`log_core/src/remote/cache.rs` has `RemoteCache` (openspec `remote-local-cache`, built for log_gpui), but nothing in log_core or log_nsh opens one. In log_nsh a Live Log Space holds its received lines in memory.

Found while building `live-tab-watch` group 0 (2026-12-15): with Warm Tab Budget now applied, a Live tab that goes Dormant lets its lines go and, when chosen again, follows again from its Starting Time / last lines. Lines written while it was Dormant and older than the Live Window are not read back, unlike rule 44's "a Remote File from its Remote Cache, then only what is new on the Device". A Warm Live tab keeps its lines in memory, counted in the budget.

## What to build

Wire log_core's `RemoteCache` into log_nsh's Live sources (Remote File and Remote Command): lines go to the cache, the view reads them through a Line Index, a Dormant tab reopens from the cache and catches up from the byte reached. Check `openspec/changes/remote-local-cache` (design, the open 9.4 measurement) for what was decided.

## Comments

2026-12-15, decided by the user: write an OpenSpec change first (proposal, design, tasks), then build.

2026-12-15: OpenSpec change `openspec/changes/live-remote-cache/` written (proposal, design, tasks, spec delta on `live-log-space`; `openspec validate --strict` passes). Main decisions:

- `RemoteCache` is restored from git (`eb9f9929^`) with `ChainSource`/`OffsetSource`; `CachedFile` is not restored.
- `LiveFile`'s text becomes `Text::Memory | Text::Cache`.
- The cache lives in `remote-cache/run-<pid>/<space id>/`.
- Dormant keeps a sleeping `LiveSpace` (sources closed, Line Index dropped, lines after the last Checkpoint cut), then reopens through `ResumeFrom` from that Checkpoint.

Open questions for the user are at the end of design.md (Load more, the Warm Tab wording, the default Live Window, Local Live File, Gone files, the same file in two spaces). Build next.

2026-12-18: built (`openspec/changes/live-remote-cache`, tasks 1–5 and 6.3). Remote File and Remote Command lines go through `RemoteCache`; a Dormant Remote tab sleeps on its cache and reads on from its checkpoint (headless test `tests/live_dormant_cache.rs`). A Log Space with a Local Live File, Browser Console or Logcat still goes Dormant the old way. Left: the 6.1 measurements, and CONTEXT.md once Open Questions 2 and 4 are answered.

2026-12-18: CONTEXT.md updated (Warm Tab, Remote Cache, Dormant Tab, rule 43). Local Live File text in memory split out as issue 16.
