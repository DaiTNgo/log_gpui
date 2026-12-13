# 08: Virtualize Bookmarks & Terminal and offload synchronous UI exports

**What to build:** Secondary views and export actions never freeze the UI on large datasets. The Bookmarks tab stays responsive even after bookmarking thousands of lines (e.g. "Bookmark All Lines" from a Focus Tab) by virtualizing its list, checking collapsed line gaps in O(1) without allocating a vector of all intermediate row indices, and keeping bookmark note edits isolated from rebuilding the Main View and Focus Pane. The Terminal tab renders streaming command output in O(viewport) via virtualization and resolves ANSI color/contrast styles once per SGR run rather than per character. Exporting Focus Tab lines, Bookmarks, or Live output runs off the UI thread, and the Inspector reads a selected row's source file name from metadata without reading the line from disk.

Parent: `.scratch/nsh-core-performance/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** done (merged into main 2026-12-13)

- [ ] The Bookmarks tab virtualizes rendering of large bookmark sets, checks whether a collapsed gap is non-empty without collecting intermediate row indices into a vector, and editing a bookmark note does not trigger visible row rebuilds in Main View or Focus Pane.
- [ ] The Terminal output list is virtualized and caches parsed ANSI runs, resolving style/contrast colors per SGR change rather than per character.
- [ ] Exporting lines, bookmarks, and command output runs on a background thread without blocking the UI, and the Inspector's location label obtains the file name without disk I/O.
- [ ] Bookmarks, Terminal, ANSI parsing, Inspector, and export tests pass.
