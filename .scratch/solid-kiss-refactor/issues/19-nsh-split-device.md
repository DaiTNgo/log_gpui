# 19: log_nsh: split the Device module

**What to build:** Device model, its store, the Remote trait, the SSH remote and the fake remote are separate modules. The fake is only compiled for tests (feature `testing`).

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Five modules, same public names re-exported
- [ ] Release build does not contain the fake remote
- [ ] Device and Devices tests pass with the feature on
