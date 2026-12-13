# 04: Prune public functions nobody calls

**What to build:** After the removals, log_core's public surface is only what log_nsh and log_core itself use. Items used only by tests become private or test-only; dead ones go. Lints keep it that way.

**Blocked by:** 03

**Status:** ready-for-agent

- [ ] `unreachable_pub` and `dead_code` warnings are clean in log_core
- [ ] Investigation and Correlation are either removed or have a written reason to stay
- [ ] OS helpers (home, user name, app data folder) live with the other file-system helpers
- [ ] log_core and log_nsh build and their tests pass
