# 18: log_nsh: the Terminal is only the console

**What to build:** Terminal Commands' model (commands.toml, loading) and the step engine that runs them live with the Commands feature; the Terminal module keeps the console. The Commands dock and tab no longer depend on the Terminal for their model.

**Blocked by:** 17

**Status:** ready-for-agent

- [ ] Commands model and engine are in the commands module
- [ ] The Terminal module only renders and drives the console
- [ ] Terminal and Commands tests pass
