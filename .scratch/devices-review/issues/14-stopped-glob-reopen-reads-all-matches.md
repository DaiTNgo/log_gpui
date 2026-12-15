# 14: A stopped Live Glob reopened reads every file matching then

**Status:** resolved

**Blocked by:** 06

## What happens

Found while building ticket 06. When a Log Space with a Stopped Live Glob is opened again, `live/picker.rs` `reopen_glob` reads every file that matches at that moment. CONTEXT.md (Stopped Live Glob, rule L23 as the agent read it) says a stopped glob adds no new matching files until resumed, so on reopen it should read only the files it already had.

The glob's files are not saved one by one today (only the glob is), so the app cannot know which files it had.

## What to build

Save the files a glob brought (with the glob, in `SourceSpec::LiveGlob`), and on reopen of a stopped glob follow only those that still exist (others are Gone as today). A resumed glob behaves as now.

## Comments

2026-12-15, decided by the user: build it: save the files a glob brought; a stopped glob reopened follows only those.

2026-12-15, resolved: `SourceSpec::LiveGlob` now keeps `files: Option<Vec<String>>`, the paths the glob brought (`#[serde(default)]`, left out when None, so saved sessions without it still load). It is kept current as the glob brings files (first Follow, reopen, each scan or Resume), on Edit… (the files kept plus those that joined), and when the user removes one of its files (`live::remove_file`). On reopen a stopped glob with a list follows only the listed files still in its folder (`live::edit::reopen_picks`); the others are not brought back, as a Gone file is not. None (a session saved before this) keeps today's behaviour: every file matching then is read, and the list is kept from then on. An empty list is not None: a stopped glob whose files are all gone reads nothing. Tests: unit `reopen_picks` in `live/edit.rs`, serde in `saved.rs`, and `tests/live_edit.rs` now puts a matching file while the stopped glob's Log Space is closed, checks it is not read on reopen, and that Resume watching adds it.
