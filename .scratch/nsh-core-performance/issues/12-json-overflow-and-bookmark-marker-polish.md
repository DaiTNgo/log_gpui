# 12: Polish edge cases in JSON parsing, column overflow, and large Bookmark/Marker edits

**What to build:** Clean up the remaining low-level performance and correctness edge cases identified in the post-implementation review. Indexing a chunk that starts with tens of thousands of unsettled continuation lines no longer falsely marks a Filter column as overflowed when those lines settle as continuations; JSON line parsing avoids O(K²) duplicate-key scans when no null fields are present, avoids cloning its span list, and ignores nested-object keys without allocating; typing into a Bookmark note on a large bookmarked set no longer rebuilds and compares the full virtualized item list on every keystroke; unrelated Bookmark or Highlight edits no longer rebuild the Marker lookup map; and the misplaced doc comment on the Unicode segment-boundary helper is restored above its function.

Parent: `.scratch/nsh-core-performance/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** done (merged into main 2026-12-13)

- [ ] A chunk whose distinct-value overflow occurred only on unsettled lines at the top of the chunk does not mark the Filter column overflowed if those lines settle as continuations of the previous chunk.
- [ ] JSON line parsing skips duplicate-key scanning when no null values exist, moves its span list directly without cloning, and discards nested-object keys without allocating.
- [ ] Editing a Bookmark note does not rebuild or compare the virtualized Bookmarks item list on every keystroke, and editing Bookmarks or Text Highlights does not rebuild the Marker row-lookup map.
- [ ] The misplaced doc comment in the Unicode text helper is placed directly above the function it documents.
- [ ] Unit and UI tests pass, including a regression test for unsettled-only continuation chunks in column indexing.
