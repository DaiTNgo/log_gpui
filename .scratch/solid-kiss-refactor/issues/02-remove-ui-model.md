# 02: Remove the GPUI-era UI model from log_core

**What to build:** log_core no longer carries the screen-state layer (UI model, its port traits and its tests) that only log_gpui used. ADR-0018 is amended: log_nsh owns its screen state; log_core is the UI-free core.

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] The UI model and its port traits are gone from log_core, with the tests that only covered them
- [ ] ADR-0018 says log_nsh owns its screen state
- [ ] log_nsh builds unchanged; log_core tests pass
