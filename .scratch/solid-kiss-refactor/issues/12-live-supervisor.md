# 12: One reconnect supervisor for live sources

**What to build:** Remote File and Remote Command live sources share one connect / serve / back off / give up loop. The long serve step of the file source is split into named steps on a per-session struct; command state uses an enum instead of a set of flags. Timing is unchanged.

**Blocked by:** 09

**Status:** ready-for-agent

- [ ] One supervisor and one give-up constant serve both live sources
- [ ] The file source's serve loop is split into step methods, none over ~80 lines
- [ ] Live tests pass (sshd tests only if asked); backoff timings unchanged
