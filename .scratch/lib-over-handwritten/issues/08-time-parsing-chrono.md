# 08: Time parsing via chrono

**What to build:** Timestamps and times of day the app parses go through chrono, already a dependency. Live resume reads RFC 3339 / journalctl timestamps (`Z` or `+0700`, with nanoseconds) through chrono and rejects impossible dates such as 31 February. Go to and the Filter share one time-of-day helper, so they accept the same input.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The hand-written RFC 3339 parser and civil-date arithmetic are gone
- [ ] Resume keeps the original text and seconds of day it uses today
- [ ] Go to and Filter accept the same times of day, including `H:MM`, `HH:MM:SS` and a fraction written with `.` or `,`
- [ ] Tests for invalid dates and both fraction separators
