## 1. Domain and spike

- [ ] 1.1 Write ADR-0045 (SSH Route and Port Forwards follow the SSH tools; Proxy command is the second exception to ADR-0039; agents never trigger it); mark ADR-0010's "ProxyCommand not supported" as replaced and add the exception note to ADR-0039
- [ ] 1.2 Spike on Windows (Cloud PC): how Win32-OpenSSH runs `ProxyCommand` (`cmd.exe /c` or direct spawn) for `ssh -W %h:%p gw` and `ncat %h %p`; record the result in design.md D3 and close its open question
- [ ] 1.3 Update `CONTEXT.md`: Device (Route, Port Forward), Jump Server (one Route choice), new terms Proxy, Proxy Command, Port Forward; MCP Server's "Allow devices" exception

## 2. Save keeps the Server (ticket 01, part 1)

- [ ] 2.1 Replace `Device::auth()` with `Device::apply_to(&mut Server)` that writes only the form's fields; `Store::save` starts from the saved Server or its copy
- [ ] 2.2 Load the agent socket, preferred key and keepalive into `Device` (`store.rs` load path)
- [ ] 2.3 Test: every `Server` field round-trips through load → Save with no edit; imported `IdentityAgent` survives a tag edit

## 3. Sign-in options and keepalive on the form (tickets 01, 02)

- [ ] 3.1 Sign in › ssh-agent: Agent choice per OS (macOS / Linux / Windows lists), Other socket… path field
- [ ] 3.2 "Use only this key" field with Browse… at `~/.ssh` (reuse `ssh_fill::key_row`), `.pub` path or `SHA256:` fingerprint
- [ ] 3.3 Test probe and connect use the chosen socket and key
- [ ] 3.4 Connection section: "Keepalive every" and "Lost after" with range checks and the "counts as lost after N s" line; make `keepalive_max_missed` reachable from log_nsh
- [ ] 3.5 Tests: form choice → `AgentSocket`; keepalive range refusal; values saved and reloaded

## 4. Route model and first-hop stream (log_core)

- [ ] 4.1 `Server.route: Route { Direct, Jump, Proxy(ProxySpec), Command(String) }`; read `jump_server_id` into `Route::Jump`, keep writing it for one version; `servers.v2.json` backup before the first new-route or forward is written
- [ ] 4.2 `remote::proxy`: SOCKS5 (no auth, RFC 1929 user/password), SOCKS4/4a, HTTP CONNECT with Basic auth; errors carry the proxy's reply
- [ ] 4.3 `remote::proxy_command`: token expansion (`%h %p %r %n %%`, unknown token error), spawn per OS (from 1.2), stdin/stdout as one stream, stderr ring of 4 KB, kill the process group / Job Object on close
- [ ] 4.4 `hub.rs`: open the first hop by Route (Direct, Proxy, Command) and pass it to `client::connect_stream`; Jump unchanged
- [ ] 4.5 Proxy password: asked through the existing secret prompt, Keychain only when remembered
- [ ] 4.6 Tests: SOCKS5/HTTP handshakes against an in-test proxy; Proxy command with a fake `nc`-like script; exit code and stderr in the error; child gone after disconnect

## 5. Route on the form (log_nsh)

- [ ] 5.1 Route section: Direct / Jump Server / Proxy / Proxy command (one choice); Proxy fields (type, host, port, user, password); Proxy command field with token check on Save
- [ ] 5.2 "via command" on the Device row and tab route line
- [ ] 5.3 Test (Test button) shows proxy refusal and Proxy command exit/stderr text
- [ ] 5.4 MCP: refuse connect / reconnect / test of a Device whose route chain has a Proxy command, with the error text; agents cannot change Route
- [ ] 5.5 Tests: form round-trip of each Route; MCP refusal including through a Jump Server

## 6. Port forwards (ticket 05)

- [ ] 6.1 `Server.forwards: Vec<Forward>` (kind, bind address and port, destination, label); validation (ports, destination required for Local/Remote)
- [ ] 6.2 `remote::forward` manager: holds a session lease while any rule is on; Local listener → `direct-tcpip`; Remote `tcpip-forward` + handler's forwarded channels → connect here; Dynamic SOCKS5 server (CONNECT only)
- [ ] 6.3 Port in use / server refusal turn the rule off with the reason; one failing rule leaves the others
- [ ] 6.4 Reconnect: rules show "reconnecting" and reopen; Sign-in Prompt Devices show "waiting for sign-in"; Disconnect turns all rules off; quitting closes all
- [ ] 6.5 Form: Port forwards section (list, Add rule, edit, delete, non-loopback warning); Device tab: switches and state per rule, which rules hold the Device
- [ ] 6.6 All rules off at app start; switching a rule on connects the Device through the normal Connect path
- [ ] 6.7 Tests: Local and Dynamic tunnels against the local test sshd (env-gated), port-in-use, lease kept with no Log Space, last rule off releases it

## 7. Import from ~/.ssh/config

- [ ] 7.1 Map `ProxyCommand` (first of ProxyJump/ProxyCommand wins, `none` = Direct), `ServerAliveInterval`, `ServerAliveCountMax` (clamped, note on the row), `LocalForward`, `RemoteForward`, `DynamicForward` (rules, off)
- [ ] 7.2 Import dialog: ProxyCommand row unticked with "Runs on this computer: <command>"; ticking it imports the Proxy command; the invitation's "Import N hosts" skips it
- [ ] 7.3 Skipped list now names `ForwardX11`, `ForwardAgent`, `CertificateFile`, `ProxyUseFdpass` instead of `ProxyCommand` / `LocalForward`
- [ ] 7.4 Tests: each new key mapped; ProxyJump vs ProxyCommand order; ProxyCommand row unticked

## 8. Close

- [ ] 8.1 Mark tickets `.scratch/ssh-device-form/01, 02, 04, 05` resolved with a pointer to this change
- [ ] 8.2 GUI smoke on macOS: Proxy command through a local `nc`, a Local tunnel, Agent choice saved; on the Cloud PC: Pageant and the Windows Proxy command form
