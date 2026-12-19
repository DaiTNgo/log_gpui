# 04: SSH: connect through a SOCKS or HTTP proxy

**Status:** needs-triage

## What happens

- `docs/research/remote-session-connection-types.md` §1.4: PuTTY, SecureCRT, Xshell, Termius and WindTerm let an SSH session go through a SOCKS4/5 or HTTP CONNECT proxy. log_nsh has only a Jump Server (another SSH Device).
- A user whose company network allows SSH out only through a proxy cannot reach a server at all today.
- `ProxyCommand` stays refused (ADR-0010), so a proxy must be a built-in option, not a command.

## Decide first

- Is there a user who needs it? The research has no number for how often it is used.
- If yes: one proxy per Device, or a saved Proxy (like a Jump Server) shared by Devices? Is the proxy password kept in the Keychain? Is `ProxyJump` + proxy (proxy to the first hop only) allowed?
- Write an ADR before building.

## What to build (once decided)

- Route section: "Through a proxy": type (SOCKS5, SOCKS4, HTTP), host, port, optional user and password. It applies to the first hop.
- The import maps nothing new; `ProxyCommand` still shows as skipped.
