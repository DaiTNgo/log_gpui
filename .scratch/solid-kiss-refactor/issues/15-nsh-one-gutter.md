# 15: log_nsh: one gutter for the grid and the Focus Pane

**What to build:** Selecting lines in the gutter works the same in the main grid and the Focus Pane because both use one gutter view and one selection routine; they differ only in how a list position maps to a row.

**Blocked by:** None (can start immediately). Commit the pending Focus Pane work first.

**Status:** ready-for-agent

- [ ] One gutter view and one press/drag selection routine
- [ ] Test ids `gutter-N` and `fp-gutter-N` unchanged
- [ ] Selection tests of both views pass
