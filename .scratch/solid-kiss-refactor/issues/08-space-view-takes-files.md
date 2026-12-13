# 08: Building a Log Space view takes its files, not the whole Log Space

**What to build:** The merged view of a Log Space is built from its files in display order (id, name, Markers, parsed file). log_nsh no longer builds a throwaway Log Space and maps paths back through a table to call it.

**Blocked by:** 03

**Status:** ready-for-agent

- [ ] The space-view builder takes the ordered files it needs
- [ ] log_nsh's merged-timeline code calls it directly
- [ ] Log Space view tests in both crates pass
