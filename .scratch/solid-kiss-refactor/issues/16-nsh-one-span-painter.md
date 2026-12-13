# 16: log_nsh: one painter for layered coloured spans

**What to build:** Search hits, Find hits, Highlight colours and field colours are laid over a line's text by one pure layering function and one renderer, instead of five copies.

**Blocked by:** 15

**Status:** ready-for-agent

- [ ] One pure layering function (unit-tested on overlaps and empty spans) and one renderer
- [ ] Grid, Focus Pane, Marks and Inspector use it with their own test-id prefixes
- [ ] Existing colour and search tests pass
