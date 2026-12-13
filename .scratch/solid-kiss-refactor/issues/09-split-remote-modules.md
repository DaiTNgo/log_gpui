# 09: Split the remote modules by job

**What to build:** Pure moves, no behaviour change: the connection hub keeps the pool, runtime and secret cache; authentication (methods, agent, host key) and the session channels (exec, shell, SFTP) get their own modules. The ssh-config import into the app's Servers leaves the OpenSSH parser. Full Read's time search and generation estimate leave the read runner.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Hub, auth and session are separate modules
- [ ] ssh-config parsing and app import are separate modules
- [ ] Full Read's time search and estimate live apart from the read plan
- [ ] Remote unit tests pass (sshd tests only if asked)
