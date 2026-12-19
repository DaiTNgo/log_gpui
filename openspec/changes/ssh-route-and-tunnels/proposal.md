## Why

The SSH form of the Device tab has less than the SSH tools users come from (MobaXterm, PuTTY, SecureCRT, Xshell, Termius, Tabby, WindTerm; `docs/research/remote-session-connection-types.md` §1.4, §2). A user behind a company proxy, or whose server is reached through `ProxyCommand`, cannot connect at all. A user who needs a tunnel next to their logs has to open another tool. Two things ADR-0010 already decided are half missing: the ssh-agent socket cannot be chosen, and Save resets the one an import set. Keepalive exists in the model but cannot be changed. The user decided on 2026-12-19 that the SSH settings follow the way those tools configure them, ProxyCommand included (tickets `.scratch/ssh-device-form/` 01, 02, 04, 05).

## What Changes

- **Sign in › ssh-agent: which agent and which key.** A choice of agent for this OS (System, 1Password, Secretive on macOS, Pageant on Windows, Other socket…) and an optional "Use only this key" (`.pub` path or `SHA256:` fingerprint). Save keeps what the Device had: the socket an import set from `IdentityAgent` is no longer reset to System.
- **Connection: keepalive.** "Keepalive every N s" (5–300) and "Lost after N missed" (1–10) on the form.
- **Route: one way to reach the Device.** Direct, Jump Server (as today), Proxy (SOCKS5, SOCKS4 or HTTP CONNECT; host, port, optional user and password), or Proxy command.
- **Proxy command.** A command, as OpenSSH's `ProxyCommand` (`%h`, `%p`, `%r`, `%n`, `%%`), run on this computer each time the Device connects; its stdin/stdout carry the SSH connection. Only the user sets it, in the form or by ticking it at import. Agents never connect a Device whose route runs one.
- **Port forwards.** Rules on an SSH Device, as Termius stores them: Local (`127.0.0.1:8080 → db.internal:5432`), Remote (`remote :9000 → localhost:3000`) and Dynamic (a SOCKS server on `127.0.0.1:1080`). Each rule has its own switch; a rule that is on keeps its Device connected, even with no log open, until it is switched off. All rules are off when the app starts.
- **Import from `~/.ssh/config` maps more.** `ProxyCommand` (row not ticked by default, the command shown), `ServerAliveInterval` / `ServerAliveCountMax`, and `LocalForward` / `RemoteForward` / `DynamicForward` (imported as rules that are off).
- **BREAKING (domain):** ADR-0010's "`ProxyCommand` is not supported" is reversed, and ADR-0039's "the app runs on this computer only what the user types into a Log Terminal" gets a second, stated exception: the Proxy command of a Device's Route. A new ADR-0045 records both.
- Out of scope: X11 forwarding, agent forwarding, Mosh, `Match` blocks, ready-made Log Command templates (ticket 03), tunnels made on behalf of ADB or Browser Devices (ADR-0033's remote adb server stays a later change that can use a Local rule).

## Capabilities

### New Capabilities
- `ssh-route`: the Route section of an SSH Device: Direct, Jump Server, Proxy (SOCKS5/SOCKS4/HTTP), Proxy command; how a proxy and a Proxy command reach the first hop; the Proxy command's tokens, shell, stderr, stop and its rules for agents and for starting by itself.
- `ssh-port-forwarding`: Local, Remote and Dynamic rules on an SSH Device; the switch per rule, keeping the Device connected, bind addresses, port clashes, state shown, off at app start, reconnect.
- `ssh-sign-in-options`: the ssh-agent socket and preferred key on the form, keepalive on the form, and Save keeping every Server field the form does not show.

### Modified Capabilities
- `ssh-config-import`: the field mapping adds `ProxyCommand`, `ServerAliveInterval`, `ServerAliveCountMax`, `LocalForward`, `RemoteForward`, `DynamicForward`; `ProxyCommand` is no longer reported as unsupported but imported unticked with its command shown.

## Impact

- **Domain:** new ADR-0045 (partly replaces ADR-0010, adds an exception to ADR-0039); `CONTEXT.md`: Device (Route, Port Forward), Jump Server, new terms Proxy, Proxy Command, Port Forward; MCP Server's "Allow devices" gets the Proxy command exception.
- **Code (log_core):** `Server` gets `route` (proxy or proxy command), `forwards`; `hub.rs` opens the first hop through a SOCKS/HTTP handshake or a child process's stdio (`client::connect_stream`, as Jump Servers already do with `channel_open_direct_tcpip`); a forward manager (local listeners → `direct_tcpip`, `tcpip_forward` with the handler's forwarded channels, a small SOCKS5 server); `ssh_config.rs` maps the new keys; `servers.json` new fields with defaults.
- **Code (log_nsh):** `Device` carries the agent socket, preferred key, keepalive, route and forwards; `Store` stops rebuilding `auth` from the form; the SSH form gets the new sections (left section index); MCP refuses to connect a Device whose route runs a Proxy command.
- **Platforms:** the Proxy command runs through `/bin/sh -c` on macOS/Linux and through `cmd.exe /c` on Windows (to confirm against Win32-OpenSSH in a spike); the child is killed with the connection (process group; Job Object on Windows).
- **Dependencies:** none expected (SOCKS and HTTP CONNECT handshakes are small; `tokio::process` is already available).
