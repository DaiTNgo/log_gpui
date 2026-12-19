# 02: SSH: keepalive cannot be changed from the form

**Status:** ready-for-agent

## What happens

- `Server` has `keepalive_interval_secs` (`KEEPALIVE_SECS_RANGE` 5..=300) and `keepalive_max_missed` (`KEEPALIVE_MISSED_RANGE` 1..=10) (`crates/log_core/src/remote/server.rs`).
- The SSH form has no field for either, so every Device keeps the defaults. A user behind a NAT or firewall that drops idle connections has no way to send keepalives more often. A user on a slow link has no way to allow more missed keepalives before the Device counts as lost.

## What to build

- In the SSH form, a "Connection" section after Route: "Keepalive every [N] s" and "Lost after [N] missed". Both fields are numeric, limited to their ranges, and show the defaults as placeholders.
- `Device` carries both values; Save writes them to the Server, and loading reads them back.
- A short hint: how long until a silent connection counts as lost (interval × missed).
- `keepalive_max_missed` is `pub(crate)` today; give log_nsh access (a getter/setter or `pub`).

## Acceptance

- Changing either field and saving changes the Server; reopening the form shows the new values.
- Values outside the range are refused with the range in the message, as Port is.
- Test: store round-trip of both values.
