# 01: Glob matching via globset, one shared matcher

**What to build:** Every place the user types or keeps a glob (Log Format globs, the Remote browse filter, glob plans and the glob watcher of Remote Files, `Host` patterns read from `~/.ssh/config`, the Open picker) matches through one shared matcher built on `globset`, instead of three hand-written recursive matchers. A pattern such as `*a*a*a*a*a*b` against a long name answers at once instead of hanging the app.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] One matcher in log_core; the three recursive matchers are gone
- [ ] The Open picker keeps its rules: case-insensitive, and a pattern with no wildcard matches as a prefix (a thin wrapper over the shared matcher)
- [ ] ssh `Host` patterns still accept only `*` and `?` (no `[..]` classes), as ssh does
- [ ] Every "is this a glob" check (log_core and log_nsh) gives the same answer for the same text
- [ ] A test with a pathological pattern finishes quickly; existing glob tests still pass
