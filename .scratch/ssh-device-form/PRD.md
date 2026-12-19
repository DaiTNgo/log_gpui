# SSH Device form: what the research says is missing

Compares the SSH form of the Device tab (`crates/log_nsh/src/devices/settings.rs`) with the research notes and ADRs, as of 2026-12-19:

- `docs/research/connection-type-coverage-vs-log-nsh.md`
- `docs/research/remote-session-connection-types.md` (§1.4 tunnels, proxies)
- `docs/research/log-access-paths-by-connection-type.md`
- ADR-0009, ADR-0010, ADR-0027, ADR-0033

## The form today

Source / Refresh from config, Host, User, Port, Test, Sign in (ssh-agent, Key file, Password), "Device asks more questions after sign-in", Route (Jump Server), Default Logs, Variables, Tags, Agents.

## Issues

| # | Issue | Why |
|---|---|---|
| 01 | Agent socket and preferred key: no choice, lost on Save | ADR-0010 decided it; log_core has it; the form drops it |
| 02 | Keepalive not on the form | `Server` has both fields; no way to change them |
| 03 | SSH Log Command templates | Research: cheapest win, no new protocol |
| 04 | SOCKS / HTTP proxy | Other tools have it; no ADR yet |
| 05 | SSH port forwarding | Other tools have it; ADR-0033 names a future use |

## Out of scope (already decided)

- `ProxyCommand`, `Match`: refused by ADR-0010; the import lists them as skipped.
- X11 forwarding, Mosh, remote desktop: log_nsh reads logs, it is not a session manager.
- Reading `~/.ssh/config` on every connection: refused by ADR-0010.
