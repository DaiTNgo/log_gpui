# 11: Keep Live control actions off synchronous rebuilds and narrow Live worker lock scope

**What to build:** Interacting with a busy Live Log Space stays responsive and respects Pause semantics even while a background worker is pumping or trimming lines. Clicking Pause, Resume, Load more, Cancel load, or Retry updates Live status without running a synchronous Space rebuild on the UI thread or committing lines from an uncommitted worker pump (so Pause freezes the view immediately, and Resume kicks off background pumping of queued lines right away). Attempting to follow an already-followed file in a Live Log Space does not bump the space version or desynchronize status counts from the displayed Space; the Live worker releases the space lock while constructing a new Space snapshot so UI actions do not stall behind builds; and idle Live ticks skip bookmark re-anchoring and redundant locking.

Parent: `.scratch/nsh-core-performance/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** done (merged into main 2026-12-13)

- [ ] Live control actions (Pause, Resume, Load more, Cancel load, Retry) update UI status without executing a synchronous Space rebuild on the UI thread; Pause never commits uncommitted lines pumped by an in-flight worker, and Resume immediately schedules a worker tick for queued lines.
- [ ] Following a file into an existing Live Log Space only increments the space version and clears single-file format state once at least one new file is actually added, and a dropped stale worker build does not publish mismatched status info against an older Space.
- [ ] The Live background worker drops the Live Space mutex before constructing the new Space snapshot so UI actions (Pause, Clear, Close, Terminal queries) do not block on full Space builds.
- [ ] Idle Live ticks with no new lines, messages, pending sign-ins, or lost connections short-circuit without re-anchoring bookmarks or repeatedly locking the Live Space.
- [ ] Automated tests cover Pause-vs-in-flight-pump isolation and duplicate-follow no-op behavior on a Live Log Space.
