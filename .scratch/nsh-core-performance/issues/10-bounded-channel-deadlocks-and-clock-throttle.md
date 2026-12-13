# 10: Avoid bounded-channel deadlocks, wire full-read backpressure, and fix progress clock throttling

**What to build:** High-throughput Remote Files, Remote Commands, and Remote Full Reads apply real backpressure without deadlocking on control commands or burning CPU on per-line clock checks. Sending Close, Pause, Restart, Replace, or Cancel while a bounded event channel is full is processed promptly instead of hanging; dropping the Remote Full Read receiver aborts downloading and decoding early instead of finishing the whole file; the production Remote Full Read path uses the bounded channel; and compressed remote decoding resets its line counter on every check interval so progress clock reads remain throttled under fast decoding.

Parent: `.scratch/nsh-core-performance/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** done (merged into main 2026-12-13)

- [ ] Remote File and Remote Command sources race bounded channel flushes/sends against incoming control commands so Close, Pause, Restart, and Replace never deadlock when the consumer stops draining.
- [ ] Remote Full Read's decode and plain-read loops check cancellation and receiver closure while sending to a full bounded channel, aborting early if cancelled or if the receiver is dropped.
- [ ] The production Remote Full Read caller constructs its channel using the bounded channel helper rather than an unbounded channel.
- [ ] Compressed Remote Full Read resets its line counter every check interval before comparing elapsed time, preventing per-line clock checks when decoding faster than the progress interval.
- [ ] Automated tests verify Close/Cancel responsiveness when the bounded channel is full, early abort on dropped receiver, and bounded-channel usage in Remote Full Read.
