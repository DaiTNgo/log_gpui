# 14: A stopped Live Glob reopened reads every file matching then

**Status:** ready-for-agent

**Blocked by:** 06

## What happens

Found while building ticket 06. When a Log Space with a Stopped Live Glob is opened again, `live/picker.rs` `reopen_glob` reads every file that matches at that moment. CONTEXT.md (Stopped Live Glob, rule L23 as the agent read it) says a stopped glob adds no new matching files until resumed, so on reopen it should read only the files it already had.

The glob's files are not saved one by one today (only the glob is), so the app cannot know which files it had.

## What to build

Save the files a glob brought (with the glob, in `SourceSpec::LiveGlob`), and on reopen of a stopped glob follow only those that still exist (others are Gone as today). A resumed glob behaves as now.

## Comments

2026-12-15, decided by the user: build it: save the files a glob brought; a stopped glob reopened follows only those.
