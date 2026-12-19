## Context

- An SSH Device is a `log_core::remote::server::Server` plus the extras log_nsh keeps (`crates/log_nsh/src/device/store.rs`). The form edits a flat `Device`; on Save, `Store` rebuilds `Server.auth` from `Device::auth()` (`store.rs:202-214`), which always writes `AgentSocket::System` and no preferred key (`device/mod.rs:241`). That is why an imported `IdentityAgent` is lost.
- `Server` already has `keepalive_interval_secs` and `keepalive_max_missed`; they survive Save only because `old_server.clone()` is reused, and the form has no field for them.
- `hub.rs` connects the first hop with `client::connect(host, port)` and every later hop through the previous one with `channel_open_direct_tcpip` + `client::connect_stream` (`hub.rs:419-431`). A proxy or a Proxy command only changes how the first hop's stream is opened.
- ADR-0010 refused `ProxyCommand`; ADR-0039 lets the app run on this computer only what the user types into a Log Terminal, and nothing by itself; agents may not run saved commands (ADR-0039, Considered Options). The user decided on 2026-12-19 to follow the SSH tools users know, ProxyCommand included.
- Research: `docs/research/remote-session-connection-types.md` §1.4 (proxy, ProxyCommand, port forwarding per tool), tickets `.scratch/ssh-device-form/01, 02, 04, 05`.

## Goals / Non-Goals

**Goals:**
- An SSH Device can be reached Direct, through a Jump Server, through a SOCKS/HTTP proxy, or through a Proxy command, as in PuTTY / Termius / WindTerm.
- Port forward rules (Local, Remote, Dynamic) per SSH Device with a switch each, as Termius stores them.
- The agent socket, preferred key and keepalive are on the form, and Save never drops a Server field the form does not show.
- `~/.ssh/config` import maps the matching OpenSSH keys.

**Non-Goals:**
- X11 forwarding, agent forwarding, Mosh, `Match`, `ProxyUseFdpass`, `CertificateFile`.
- Tunnels made by ADB or Browser Devices for themselves (ADR-0033 remote adb server): later, on top of a Local rule.
- Log Command templates for SSH (ticket 03).
- A Proxy, Jump Server and Proxy command chained on the same hop (only one Route per Device; a Jump Server's own Route applies to it).

## Decisions

### D1. Route is one choice per Device

```
 Route:  ( ) Direct
         ( ) Jump Server   [lab-gw ▾]
         ( ) Proxy         [SOCKS5 ▾] host [  ] port [1080] user [  ] password (asked / Keychain)
         ( ) Proxy command [ssh -W %h:%p gw.corp            ]
```

`Server` gets `route: Route { Direct, Jump(id), Proxy(ProxySpec), Command(String) }`; `jump_server_id` is read into `Route::Jump` on load and kept written for one version so a rollback still works. A chain still works because a Jump Server is a Device with its own Route: `db → Jump bastion`, `bastion → Proxy SOCKS5 corp:1080`.
*Alternatives:* proxy and jump on the same Device (PuTTY's "proxy type SSH" plus a proxy) — more fields, and the same result is reached through the Jump Server's own Route.

### D2. How the first hop's stream is made

```
 Direct        TcpStream::connect(host, port)                         ─┐
 Proxy SOCKS   TcpStream → SOCKS5/4 CONNECT host:port                  ├─▶ client::connect_stream(...)
 Proxy HTTP    TcpStream → "CONNECT host:port HTTP/1.1" → 200          │
 Command       child process, stdin+stdout joined as one AsyncRead/Write ─┘
 Jump          previous hop's channel_open_direct_tcpip (unchanged)
```

SOCKS5 with no auth or user/password (RFC 1929), SOCKS4/4a, HTTP CONNECT with optional Basic auth: written in `log_core::remote::proxy` (about 200 lines), no new crate. The proxy password follows the Device's "remember" rule: asked, kept in the Keychain only if the user says so.

### D3. The Proxy command

- Tokens as OpenSSH: `%h` host, `%p` port, `%r` user, `%n` the name as typed (the Device's host field), `%%`. Unknown `%x` refuses Save with "Unknown token %x".
- Run like OpenSSH: Unix `/bin/sh -c "exec <command>"`; Windows `cmd.exe /d /c <command>` (Win32-OpenSSH's behaviour to be confirmed in task 1.2; if it runs without a shell, follow it).
- Working folder: home. Environment: the app's.
- stdin/stdout are the SSH stream; stderr is kept (last 4 KB) and shown in the Test result and the connection error ("Proxy command exited 255: ssh: connect to host gw.corp port 22: Connection refused").
- Killed with the connection: process group + `killpg` on Unix, Job Object on Windows (as ADR-0039's Log Terminal); after a crash, a left child is not reported (it dies when its stdin closes in the usual `ssh -W` / `nc` cases).
- **When it runs.** Whenever the Device connects: the user connecting, opening a Log Space that reads it, a port forward switched on, a reconnect after a lost connection. This is the stated exception to ADR-0039's "nothing starts by itself": the command was written by the user for this purpose, it is part of the connection like the network, and reopening the app starts nothing by itself because nothing connects by itself at start (ADR-0027).
- **Agents.** The MCP server SHALL NOT connect, reconnect or test a Device whose route (its own or that of any Jump Server in its chain) runs a Proxy command, even with "Allow devices" and "Agents may use this Device"; it may read lines of one the user connected. Agents never set or change Route. This keeps ADR-0039's "agents do not run saved commands".
- **Visible.** The Device row and tab show "via command" next to the route line, so a user reading the list sees a command runs.
*Alternatives:* ask before every run (PuTTY does not; a reconnect loop would ask over and over); forbid reconnect for such Devices (breaks the daily case of a corp gateway); keep refusing (the user decided otherwise).

### D4. Port forwards: rules with a switch, Termius-style

`Server.forwards: Vec<Forward { id, kind: Local|Remote|Dynamic, bind_addr, bind_port, dest_host, dest_port, label }>`; the on/off state is **not** saved (all off at start, D6).

```
 Local    listen bind_addr:bind_port here ──accept──▶ channel_open_direct_tcpip(dest) ──▶ copy both ways
 Remote   tcpip_forward(bind_addr, bind_port) on server ──▶ handler.server_channel_open_forwarded_tcpip ──▶ TcpStream::connect(dest) here
 Dynamic  SOCKS5 server on bind_addr:bind_port here (no auth, CONNECT only) ──▶ channel_open_direct_tcpip(requested)
```

- Default bind is `127.0.0.1` (Local, Dynamic) and the server's default for Remote. Another address (`0.0.0.0`) is allowed with a warning: "Anyone on your network can use this tunnel".
- The forward manager lives beside the hub in `log_core::remote::forward`; it holds a connection lease on the Device's session like a Log Space does, so the session stays while any rule is on.
*Alternatives:* tunnels only made by the Devices that need them (explored 2026-12-19, rejected: the user wants the tools' model).

### D5. Keeping the Device connected

A rule switched on connects the Device if it is not (same path as Connect, so Sign-in Prompts, host key questions and the Proxy command apply). While any rule is on, the session is kept even with no log open; switching the last one off releases the lease. On a lost connection, rules show "reconnecting" and are reopened after the hub reconnects; a Device that needs Sign-in Prompts waits for Retry (ADR-0010 L17), its rules show "waiting for sign-in".

### D6. Nothing on at start

Rules are off when the app starts, whatever they were at quit. Termius-style auto-start is not offered in this change: it would connect (and maybe run a Proxy command) with nobody asking. A later "Start with the app" switch can be decided on its own.

### D7. Save keeps what the form does not show

`Store::save` starts from the saved `Server` (or the copy) and writes only the fields the form edits: name, host, user, port, sign-in (with socket and preferred key), asks, keepalive, route, forwards, tags. `Device::auth()` is replaced by `Device::apply_to(&mut Server)`. A test round-trips every `Server` field through load → Save with no edit.

### D8. Agent socket choices per OS

| OS | Choices |
|---|---|
| macOS | System (`SSH_AUTH_SOCK`), 1Password, Secretive, Other socket… |
| Linux | System, 1Password, Other socket… |
| Windows | System (OpenSSH agent pipe), 1Password (same pipe), Pageant |

"Use only this key": a `.pub` path (Browse… at `~/.ssh`) or a `SHA256:` fingerprint; empty = every key. Matches ADR-0010's presets; no new probing.

### D9. Import

`ssh_config.rs` maps `ProxyCommand` (Route Command; `none` = Direct; when both `ProxyJump` and `ProxyCommand` are set, the first one in the file wins, as OpenSSH), `ServerAliveInterval` (0 = keepalive off is not allowed; clamped to 5–300 with a note), `ServerAliveCountMax` (clamped 1–10), `LocalForward`, `RemoteForward`, `DynamicForward` (rules, off). A row with `ProxyCommand` is shown unticked with "Runs on this computer: <command>"; the Import invitation's "Import N hosts" does not import it (as today for unticked rows).

## Risks / Trade-offs

- [A Proxy command can run anything, also on reconnect] → only the user writes or ticks it; the row says "via command"; agents never trigger it; nothing connects at start.
- [Windows quoting differs from OpenSSH's] → spike task 1.2 runs the usual `ssh -W %h:%p gw` and `nc` forms through Win32-OpenSSH and the app; the result decides `cmd.exe /c` vs direct spawn.
- [A tunnel bound to `0.0.0.0` exposes the remote network] → default `127.0.0.1`, warning on any other address.
- [Port already in use] → the rule stays off with "Port 8080 is in use"; no retry loop.
- [Remote forward refused by the server (`GatewayPorts`, `AllowTcpForwarding no`)] → the rule shows the server's refusal; others continue.
- [A held session keeps a VPN/jump link busy] → rules are off at start; the tab shows which rules hold the Device.

## Migration Plan

- `servers.json` gets `route`, `forwards`, `agent socket`/`preferred_key` already exist; all with defaults. Before the first Server with a non-Direct, non-Jump route or a forward is written, the old file is kept as `servers.v2.json` (as ADR-0010 did with `servers.v1.json`). `jump_server_id` keeps being written for one version.
- Rollback: an older app reads `servers.v2.json`; Devices with Proxy / Proxy command lose that route.

## Open Questions

- Windows: does Win32-OpenSSH run `ProxyCommand` through `cmd.exe` or directly? (task 1.2)
- Should a Device with a Proxy command reconnect by itself after a lost connection, or wait for Retry like Sign-in Prompt Devices? Current decision: reconnect (D3); revisit if the user wants it stricter.
- Remote forward listening on all server interfaces needs `GatewayPorts`; show a hint when the server binds to loopback anyway?
