# 01: SSH: no choice of agent socket or preferred key, and Save resets them to System

**Status:** ready-for-agent

## What happens

- ADR-0010 decided that ssh-agent sign-in can use `SSH_AUTH_SOCK`, 1Password, Secretive, a chosen socket, and Pageant on Windows. log_core has it: `AuthMethod::Agent { socket: AgentSocket, preferred_key: Option<String> }` (`crates/log_core/src/remote/server.rs`).
- The form shows only "ssh-agent", with no socket and no key.
- `Device::auth()` always builds `Agent { socket: Default::default(), preferred_key: None }` (`crates/log_nsh/src/device/mod.rs:241`). `Store` then writes `s.auth = d.auth()` on every Save (`crates/log_nsh/src/device/store.rs:214`).
- So a Server imported from `~/.ssh/config` with `IdentityAgent` (1Password, Secretive) becomes System agent the first time its Device is saved, and connects with the wrong agent after that.
- Loading the store also drops them: `AuthMethod::Agent { .. } => (SignIn::Agent, …)` (`store.rs:85`).

## What to build

- Keep `socket` and `preferred_key` on `Device` (loaded from the Server, written back on Save). A Device that never touched them keeps what the Server had.
- Under Sign in → ssh-agent: an "Agent" choice with the presets for this OS (macOS: System, 1Password, Secretive, Other socket…; Windows: System, 1Password, Pageant; Linux: System, 1Password, Other socket…) and a path field for Other.
- "Use only this key" (optional): a `.pub` path or a `SHA256:` fingerprint. Empty means every key the agent has.
- Test uses the chosen socket and key.

## Acceptance

- A Server with `Agent { socket: OnePassword, preferred_key: Some(..) }` keeps both after opening its Device and pressing Save with no change.
- Choosing Secretive and saving writes `AgentSocket::Secretive`.
- Windows shows Pageant; macOS shows Secretive; neither shows the other's.
- Tests: store round-trip of the socket and key; form choice writes the right `AgentSocket`.
