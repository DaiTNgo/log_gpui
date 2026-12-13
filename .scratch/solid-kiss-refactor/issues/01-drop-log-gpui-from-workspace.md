# 01: Take log_gpui out of the workspace

**What to build:** The root workspace builds and tests only log_core (log_nsh keeps its own workspace). log_gpui stays on disk but is no longer a member, so nothing in log_core has to keep compiling for it. The one helper log_nsh takes from the UI model (the Log Format glob list) moves next to the Log Format.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] log_gpui is no longer a workspace member; its folder is untouched
- [ ] The glob-list helper lives with the Log Format in log_core; log_nsh calls it there
- [ ] log_core and log_nsh build; log_core tests and the log_nsh tests touching formats pass
- [ ] The core dependency check (no UI crates in log_core) still passes
