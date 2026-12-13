# 14: log_nsh: trim the workspace handle

**What to build:** The workspace handle drops a field nobody reads, keeps the toast as one optional value, keeps the Open picker's state in one struct, and the Bottom View's tab enum lives with the Bottom View.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The unread picker-menu flag is gone
- [ ] Toast text, undo, action and sequence are one optional value
- [ ] Picker fields are one struct
- [ ] Tests pass with the same test ids
